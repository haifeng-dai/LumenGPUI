//! 附件同步服务模块
//!
//! 前端服务层：负责基于对象键（objects/v1/<attachment_id>）的新协议文件同步流程编排。
//! 底层文件操作和远端协议由 `crates/file/` 实现。

use super::diagnostics::{error_details, error_message};
use crate::runtime::RUNTIME;
use crate::sync::SyncError;
use anyhow::{Context, Result, anyhow};
use database::Database;
use file::{
    AttachmentBackend, DeleteObjectResult, LocalFileManager, UpdateObjectResult, UploadObjectResult,
};
use models::file_sync::{
    AttachmentFileBaseline, AttachmentFileConflict, AttachmentFileGuard, AttachmentFileProblem,
    AttachmentFileProblemKind, AttachmentPendingDownload, AttachmentSyncSnapshot, LocalFileCache,
    WebDavSetupDirection,
};
use sha2::{Digest, Sha256};

use log::{debug, error, info, warn};
use models::Attachment;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// 文件同步目标的就绪状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FilePreflight {
    /// 后端未启用
    BackendDisabled,
    /// 当前目标未确认，需要显式选择处理方向
    InitializationRequired,
    /// 本机已确认当前配置目标，就绪执行文件同步
    Ready { target_fingerprint: String },
    /// 探测发生网络或解析错误
    Error(String),
}

/// 单个附件的文件同步动作计划
#[derive(Debug, Clone, PartialEq, Eq)]
enum FileActionPlan {
    /// 活跃且本地存在，远端对象不存在：Create-Only 上传
    Upload {
        attachment_id: String,
        object_key: String,
        local_path: PathBuf,
    },
    /// FILE-001: 两端存在且 baseline 版本与远端一致，但本地内容已变：CAS 条件更新
    UpdateObject {
        attachment_id: String,
        object_key: String,
        local_path: PathBuf,
        expected_remote_version: String,
        local_sha256: String,
    },
    /// 活跃且本地缺失，远端对象存在：安全下载（adopt_baseline 表示是否在首次见库时直接采用基线）
    Download {
        attachment_id: String,
        object_key: String,
        target_file_name: String,
        expected_local_hash: Option<String>,
        local_file_cache: Option<LocalFileCache>,
        adopt_baseline: bool,
    },
    /// 软删除且远端对象存在：条件删除远端对象（FILE-003）
    Delete {
        attachment_id: String,
        object_key: String,
        expected_remote_version: String,
    },
    /// 活跃、本地缺失且远端缺失：物理丢失，零写入
    UnrecoverableMissing {
        attachment_id: String,
    },
    /// 对应附件或所属文献有未解决的元数据冲突，保留文件。
    MetadataConflict {
        attachment_id: String,
    },
    InvalidMetadata {
        attachment_id: String,
    },
    LocalUnavailable {
        attachment_id: String,
    },
    /// 软删除且远端对象已不存在：清理残留 Baseline
    ClearBaseline {
        attachment_id: String,
    },
    /// 状态完全一致且 Baseline 匹配：跳过
    Skip {
        attachment_id: String,
        local_file_cache: Option<LocalFileCache>,
    },
    /// 远端与本地散列冲突
    FileConflict {
        attachment_id: String,
        object_key: String,
        remote_version: String,
        local_sha256: String,
    },
    /// 远端版本未知或本地哈希无法计算导致的分歧
    UnknownVersionDivergence {
        attachment_id: String,
        object_key: String,
        remote_version: String,
        local_sha256: String,
    },
}

use super::landing::{LandOutcome as SafeDownloadLandOutcome, LandingRequest};

/// 文件同步轮次汇总统计
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileRoundSummary {
    pub failure: Option<models::sync::SyncFailure>,
    pub preflight: FilePreflight,
    pub uploaded: usize,
    pub downloaded: usize,
    pub deleted: usize,
    pub skipped: usize,
    pub waiting: usize,
    pub failed: usize,
    pub conflicts: usize,
    pub unknown_divergence: usize,
    pub pending_download: usize,
    pub unrecoverable_missing: usize,
    pub problems: Vec<AttachmentFileProblem>,
}

/// 附件同步状态/冲突查询结果（纯数据模型，供 UI 获取只读诊断展示）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentSyncIssue {
    /// 存在明确文件冲突（两端均发生修改）
    FileConflict,
    /// 存在未知版本分歧（首次见库内容不同或缺少 baseline）
    UnknownDivergence,
    /// 等待按需下载
    PendingDownload,
}

/// 打开前准备完成后的纯数据结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedAttachment {
    pub attachment_id: String,
    pub local_path: PathBuf,
    pub issue: Option<AttachmentSyncIssue>,
}

/// 打开前准备失败的类型化错误分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareAttachmentErrorKind {
    UnrecoverableMissing,
    Conflict,
    BackendUnavailable,
    LocalWrite,
    InvalidState,
}

/// 类型化准备错误；Display 仅暴露脱敏类别说明。
#[derive(Debug)]
pub struct PrepareAttachmentError {
    kind: PrepareAttachmentErrorKind,
    message: String,
}

impl PrepareAttachmentError {
    fn new(kind: PrepareAttachmentErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn kind(&self) -> PrepareAttachmentErrorKind {
        self.kind
    }
}

impl std::fmt::Display for PrepareAttachmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PrepareAttachmentError {}

pub fn classify_prepare_attachment_error(error: &anyhow::Error) -> PrepareAttachmentErrorKind {
    error
        .downcast_ref::<PrepareAttachmentError>()
        .map(PrepareAttachmentError::kind)
        .unwrap_or(PrepareAttachmentErrorKind::InvalidState)
}

fn prepare_error(kind: PrepareAttachmentErrorKind, message: impl Into<String>) -> anyhow::Error {
    PrepareAttachmentError::new(kind, message).into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileTarget {
    target_fingerprint: String,
    backend_kind: String,
}

/// 附件同步服务
pub(crate) struct FileSyncService {
    db: Arc<Database>,
    file_manager: LocalFileManager,
    backend: Arc<tokio::sync::Mutex<Box<dyn AttachmentBackend>>>,
    on_demand: AtomicBool,
    notify_ui: Arc<dyn Fn() + Send + Sync>,
    notify_download_started: Arc<dyn Fn() + Send + Sync>,
}

impl std::fmt::Debug for FileSyncService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileSyncService")
            .field("db", &self.db)
            .field("file_manager", &self.file_manager)
            .field("on_demand", &self.on_demand.load(Ordering::Relaxed))
            .finish()
    }
}

impl FileSyncService {
    pub(crate) fn new(
        db: Arc<Database>,
        file_manager: LocalFileManager,
        backend: Box<dyn AttachmentBackend>,
        notify_ui: Arc<dyn Fn() + Send + Sync>,
        notify_download_started: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        info!("存储管理: [File] 正在初始化文件同步服务 (新对象协议)...");

        Self {
            db,
            file_manager,
            backend: Arc::new(tokio::sync::Mutex::new(backend)),
            on_demand: AtomicBool::new(false),
            notify_ui,
            notify_download_started,
        }
    }

    pub(crate) async fn swap_backend(&self, backend: Box<dyn AttachmentBackend>) {
        info!("存储管理: [File] 正在更换后端适配器");
        let mut b = self.backend.lock().await;
        *b = backend;
        info!("存储管理: [File] 后端适配器更换完成");
    }

    pub(crate) fn set_on_demand(&self, on_demand: bool) {
        debug!("存储管理: [File] 设置按需下载模式: {on_demand}");
        self.on_demand.store(on_demand, Ordering::Relaxed);
    }

    pub(crate) fn is_on_demand(&self) -> bool {
        self.on_demand.load(Ordering::Relaxed)
    }

    /// 查询指定附件在当前已配置目标中的同步/冲突状态。
    pub(crate) async fn get_attachment_sync_issue(
        &self,
        attachment_id: &str,
    ) -> Result<Option<AttachmentSyncIssue>> {
        let Some(target) = self.current_target().await? else {
            return Ok(None);
        };
        self.sync_issue_for_target(attachment_id, &target.target_fingerprint)
    }

    /// 查询指定附件在显式指定目标中的同步/冲突状态（不猜测“当前库”）。
    pub(crate) fn sync_issue_for_target(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
    ) -> Result<Option<AttachmentSyncIssue>> {
        let conflicts = self
            .db
            .get_attachment_file_conflicts(attachment_id, target_fingerprint)?;
        if conflicts.iter().any(|c| c.reason == "file_conflict") {
            return Ok(Some(AttachmentSyncIssue::FileConflict));
        }
        if conflicts.iter().any(|c| c.reason == "unknown_divergence") {
            return Ok(Some(AttachmentSyncIssue::UnknownDivergence));
        }

        if self
            .db
            .get_pending_download(attachment_id, target_fingerprint)?
            .is_some()
        {
            return Ok(Some(AttachmentSyncIssue::PendingDownload));
        }

        Ok(None)
    }

    /// 本地附件打开时只读持久化目标状态，避免为诊断信息等待正在执行的后端请求。
    fn sync_issue_for_active_target(&self, attachment_id: &str) -> Option<AttachmentSyncIssue> {
        let target = self.db.get_sync_meta("active_file_target").ok().flatten()?;
        if target.is_empty() {
            return None;
        }
        self.sync_issue_for_target(attachment_id, &target)
            .ok()
            .flatten()
    }

    async fn current_target(&self) -> Result<Option<FileTarget>> {
        let backend = self.backend().await;
        if !backend.is_enabled() {
            return Ok(None);
        }
        Ok(Some(FileTarget {
            target_fingerprint: backend.configuration_fingerprint().await?,
            backend_kind: backend.name().into(),
        }))
    }

    async fn import_legacy_target(
        &self,
        backend: &dyn AttachmentBackend,
        target: &str,
    ) -> Result<()> {
        let Some(legacy) = backend.legacy_configuration_fingerprint().await? else {
            return Ok(());
        };
        let bindings = self.db.legacy_file_bindings()?;
        let matches: Vec<_> = bindings
            .iter()
            .filter(|binding| {
                binding.backend_kind == backend.name() && binding.backend_fingerprint == legacy
            })
            .collect();
        if matches.len() == 1 {
            self.db.import_file_target(&matches[0].legacy_id, target)?;
        }
        Ok(())
    }

    /// 用户已确认本次目标及方向；只做切换，不在这里触发普通下载或删除云端文件。
    pub(crate) async fn confirm_webdav_setup(&self, direction: WebDavSetupDirection) -> Result<()> {
        let backend = self.backend().await;
        if backend.name() != "webdav" || !backend.is_enabled() {
            anyhow::bail!(SyncError::BackendUnavailable);
        }
        let target_fingerprint = backend.configuration_fingerprint().await?;
        self.db
            .set_sync_meta("active_file_target", &target_fingerprint)?;
        backend.prepare_target().await?;
        self.import_legacy_target(backend.as_ref(), &target_fingerprint)
            .await?;
        self.db.reset_file_target_state(&target_fingerprint)?;
        let snapshots = self.db.attachment_sync_snapshots()?;
        match direction {
            WebDavSetupDirection::UseRemote => {
                let manager = self.file_manager.clone();
                tokio::task::spawn_blocking(move || -> Result<()> {
                    // Move only managed attachments; retained recovery files stay accessible.
                    if !manager.get_attachments_dir().is_dir() {
                        anyhow::bail!(SyncError::LocalUnavailable);
                    }
                    for snapshot in snapshots {
                        let path = Path::new(&snapshot.file_path);
                        if path.try_exists()? {
                            if !path.is_file() {
                                anyhow::bail!(
                                    "附件路径不是普通文件，已停止切换: {}",
                                    path.display()
                                );
                            }
                            manager.trash_file(&snapshot.file_path)?;
                        }
                    }
                    Ok(())
                })
                .await??;
            }
            WebDavSetupDirection::UseLocal => {
                for snapshot in snapshots.iter().filter(|snapshot| {
                    !snapshot.is_deleted && snapshot.literature_deleted == Some(false)
                }) {
                    let path = PathBuf::from(&snapshot.file_path);
                    if !path.try_exists()? {
                        continue;
                    }
                    let key = models::file_sync::object_key_from_attachment_id(&snapshot.id)
                        .map_err(|error| anyhow!(error))?;
                    let hash_before = compute_file_hash(&path)?;
                    let remote_version =
                        backend.overwrite_object(key.clone(), path.clone()).await?;
                    commit_attachment_success(
                        &self.db,
                        &target_fingerprint,
                        &key,
                        &remote_version,
                        &hash_before,
                        &snapshot.file_path,
                        &AttachmentFileGuard {
                            attachment_id: snapshot.id.clone(),
                            version: snapshot.version,
                            file_path: snapshot.file_path.clone(),
                        },
                        true,
                    )?;
                }
            }
        }
        self.db.confirm_file_target(&target_fingerprint)?;
        self.db.set_webdav_setup_pending(false)?;
        (self.notify_ui)();
        Ok(())
    }

    async fn reconcile_conflict_presence(&self, id: &str, target: &str) -> Result<Option<bool>> {
        let ready = self.ready_target().await?;
        if ready.target_fingerprint != target {
            anyhow::bail!(SyncError::TargetChanged);
        }
        let snapshot = self
            .db
            .attachment_sync_snapshot(id)?
            .ok_or_else(|| anyhow!(SyncError::LocalUnavailable))?;
        let backend = self.checked_backend(&ready).await?;
        let key =
            models::file_sync::object_key_from_attachment_id(id).map_err(|error| anyhow!(error))?;
        let remote_present = backend
            .list_objects()
            .await?
            .iter()
            .any(|entry| entry.object_key == key);
        drop(backend);
        if !snapshot.is_deleted
            && snapshot.literature_deleted == Some(false)
            && classify_local_file(&snapshot.file_path) == LocalFileState::RegularFile
            && remote_present
        {
            return Ok(None);
        }
        let run_id = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let result = self
            .sync_file_round_for(Some(id), &run_id)
            .await
            .inspect_err(|error| {
                error!(
                    "[Sync][run={run_id}][stage=on_demand] attachment_id={id} {}",
                    error_details(error)
                );
            })?;
        if result.failed > 0 || result.unrecoverable_missing > 0 {
            anyhow::bail!(SyncError::LocalUnavailable);
        }
        let unresolved = self
            .db
            .get_attachment_file_conflicts(id, target)?
            .iter()
            .any(|conflict| {
                matches!(
                    conflict.reason.as_str(),
                    "file_conflict" | "unknown_divergence" | "recovery_required"
                )
            });
        Ok(Some(!unresolved && result.waiting == 0))
    }

    async fn conflict_context(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<(Attachment, AttachmentFileConflict, FileTarget, PathBuf)> {
        let ready = self.ready_target().await?;
        if ready.target_fingerprint != target_fingerprint {
            anyhow::bail!(SyncError::TargetChanged);
        }
        let conflict = self
            .db
            .get_attachment_file_conflicts(attachment_id, target_fingerprint)?
            .into_iter()
            .find(|item| item.reason == reason)
            .ok_or_else(|| anyhow!(SyncError::ConflictMissing))?;
        let attachment = self
            .db
            .get_attachment(attachment_id)?
            .ok_or_else(|| anyhow!(SyncError::LocalUnavailable))?;
        if self.db.list_sync_conflicts()?.iter().any(|conflict| {
            (conflict.entity_type == "attachments" && conflict.entity_id == attachment.id)
                || (conflict.entity_type == "literatures"
                    && conflict.entity_id == attachment.literature_id)
        }) {
            anyhow::bail!(SyncError::LocalChanged);
        }
        let path = PathBuf::from(&attachment.file_path);
        if !path.is_absolute() {
            anyhow::bail!(SyncError::LocalUnavailable);
        }
        Ok((attachment, conflict, ready, path))
    }

    async fn current_remote_version(&self, ready: &FileTarget, object_key: &str) -> Result<String> {
        let backend = self.checked_backend(ready).await?;
        let entries = backend.list_objects().await?;
        drop(backend);
        let mut matches = entries
            .into_iter()
            .filter(|entry| entry.object_key == object_key);
        let entry = matches
            .next()
            .ok_or_else(|| anyhow!(SyncError::RemoteMissing))?;
        if matches.next().is_some() || entry.remote_version.is_empty() {
            anyhow::bail!(SyncError::RemoteChanged);
        }
        Ok(entry.remote_version)
    }

    /// Resolve one conflict by explicitly keeping the current local bytes.
    pub(crate) async fn resolve_conflict_keep_local(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<()> {
        if let Some(resolved) = self
            .reconcile_conflict_presence(attachment_id, target_fingerprint)
            .await?
        {
            return if resolved {
                Ok(())
            } else {
                Err(anyhow!(SyncError::LocalChanged))
            };
        }
        let (attachment, conflict, ready, path) = self
            .conflict_context(attachment_id, target_fingerprint, reason)
            .await?;
        if classify_local_file(&path) != LocalFileState::RegularFile {
            anyhow::bail!(SyncError::LocalUnavailable);
        }
        let local_hash = compute_file_hash(&path)?;
        if local_hash != conflict.local_sha256 {
            anyhow::bail!(SyncError::LocalChanged);
        }
        let remote_version = self
            .current_remote_version(&ready, &conflict.object_key)
            .await?;
        if remote_version != conflict.remote_version {
            anyhow::bail!(SyncError::RemoteChanged);
        }
        let backend = self.checked_backend(&ready).await?;
        let result = backend
            .update_object_if_version(conflict.object_key.clone(), path.clone(), remote_version)
            .await?;
        drop(backend);
        let new_remote_version = match result {
            UpdateObjectResult::Updated(version) if !version.is_empty() => version,
            UpdateObjectResult::VersionConflict => anyhow::bail!(SyncError::RemoteChanged),
            UpdateObjectResult::Unsupported => anyhow::bail!(SyncError::Unsupported),
            _ => anyhow::bail!(SyncError::OperationFailed),
        };
        commit_attachment_success(
            &self.db,
            target_fingerprint,
            &conflict.object_key,
            &new_remote_version,
            &local_hash,
            &attachment.file_path,
            &attachment_guard(&attachment),
            true,
        )?;
        super::landing::acknowledge_retained(&self.db, attachment_id, target_fingerprint)?;
        Ok(())
    }

    /// Resolve one conflict by explicitly replacing the local file with the
    /// current remote bytes, after validating both snapshots again.
    pub(crate) async fn resolve_conflict_take_remote(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<()> {
        if let Some(resolved) = self
            .reconcile_conflict_presence(attachment_id, target_fingerprint)
            .await?
        {
            return if resolved {
                Ok(())
            } else {
                Err(anyhow!(SyncError::LocalChanged))
            };
        }
        let (attachment, conflict, ready, path) = self
            .conflict_context(attachment_id, target_fingerprint, reason)
            .await?;
        if classify_local_file(&path) != LocalFileState::RegularFile {
            anyhow::bail!(SyncError::LocalUnavailable);
        }
        let local_hash = compute_file_hash(&path)?;
        if local_hash != conflict.local_sha256 {
            anyhow::bail!(SyncError::LocalChanged);
        }
        let remote_version = self
            .current_remote_version(&ready, &conflict.object_key)
            .await?;
        if remote_version != conflict.remote_version {
            anyhow::bail!(SyncError::RemoteChanged);
        }
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("本地文件路径无父目录"))?;
        let temp = parent.join(format!(".tmp.conflict.{}", uuid::Uuid::new_v4()));
        let backend = self.checked_backend(&ready).await?;
        let downloaded = match backend
            .download_object(conflict.object_key.clone(), temp.clone())
            .await
        {
            Ok(version) => version,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temp).await;
                return Err(error);
            }
        };
        drop(backend);
        let downloaded = match downloaded {
            Some(version) => version,
            None => {
                let _ = tokio::fs::remove_file(&temp).await;
                anyhow::bail!(SyncError::RemoteMissing);
            }
        };
        match self
            .land_downloaded_object(LandingRequest {
                attachment_id: attachment_id.into(),
                target_fingerprint: target_fingerprint.into(),
                object_key: conflict.object_key.clone(),
                temporary: temp,
                target: path,
                observed_version: remote_version,
                downloaded_version: downloaded,
                expected_hash: Some(local_hash),
                expected: attachment_guard(&attachment),
                compare_only: false,
                user_confirmed: true,
            })
            .await
        {
            SafeDownloadLandOutcome::Replaced | SafeDownloadLandOutcome::AdoptedExisting => {
                super::landing::acknowledge_retained(&self.db, attachment_id, target_fingerprint)?;
                Ok(())
            }
            SafeDownloadLandOutcome::Deferred => anyhow::bail!(SyncError::DocumentOpen),
            _ => anyhow::bail!(SyncError::OperationFailed),
        }
    }

    /// Re-read both sides. Equal bytes establish a new baseline; unequal
    /// bytes refresh the conflict snapshot without choosing either side.
    pub(crate) async fn recheck_conflict(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<bool> {
        if let Some(resolved) = self
            .reconcile_conflict_presence(attachment_id, target_fingerprint)
            .await?
        {
            return Ok(resolved);
        }
        let (attachment, conflict, ready, path) = self
            .conflict_context(attachment_id, target_fingerprint, reason)
            .await?;
        if classify_local_file(&path) != LocalFileState::RegularFile {
            anyhow::bail!(SyncError::LocalUnavailable);
        }
        let local_hash = compute_file_hash(&path)?;
        let remote_version = self
            .current_remote_version(&ready, &conflict.object_key)
            .await?;
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("本地文件路径无父目录"))?;
        let temp = parent.join(format!(".tmp.recheck.{}", uuid::Uuid::new_v4()));
        let backend = self.checked_backend(&ready).await?;
        let downloaded = match backend
            .download_object(conflict.object_key.clone(), temp.clone())
            .await
        {
            Ok(version) => version,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temp).await;
                return Err(error);
            }
        };
        drop(backend);
        let downloaded = match downloaded {
            Some(version) => version,
            None => {
                let _ = tokio::fs::remove_file(&temp).await;
                anyhow::bail!(SyncError::RemoteMissing);
            }
        };
        if downloaded != remote_version {
            let _ = tokio::fs::remove_file(&temp).await;
            anyhow::bail!(SyncError::RemoteChanged);
        }
        let remote_hash = match compute_file_hash(&temp) {
            Ok(hash) => hash,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temp).await;
                return Err(error.into());
            }
        };
        let _ = tokio::fs::remove_file(&temp).await;
        if remote_hash == local_hash {
            commit_attachment_success(
                &self.db,
                target_fingerprint,
                &conflict.object_key,
                &remote_version,
                &local_hash,
                &attachment.file_path,
                &attachment_guard(&attachment),
                false,
            )?;
            super::landing::acknowledge_retained(&self.db, attachment_id, target_fingerprint)?;
            return Ok(true);
        }
        self.db.upsert_file_conflict(&AttachmentFileConflict {
            attachment_id: attachment_id.to_string(),
            target_fingerprint: target_fingerprint.to_string(),
            object_key: conflict.object_key,
            remote_version,
            local_sha256: local_hash,
            reason: reason.to_string(),
            created_at: chrono::Utc::now().timestamp(),
        })?;
        Ok(false)
    }

    async fn ready_target(&self) -> Result<FileTarget> {
        let target_fingerprint = match self.preflight().await {
            FilePreflight::Ready { target_fingerprint } => target_fingerprint,
            FilePreflight::BackendDisabled => {
                return Err(prepare_error(
                    PrepareAttachmentErrorKind::BackendUnavailable,
                    "文件同步后端未启用",
                ));
            }
            FilePreflight::InitializationRequired => {
                return Err(prepare_error(
                    PrepareAttachmentErrorKind::InvalidState,
                    "文件资料库未就绪",
                ));
            }
            FilePreflight::Error(_) => {
                return Err(prepare_error(
                    PrepareAttachmentErrorKind::BackendUnavailable,
                    "文件资料库探测失败",
                ));
            }
        };

        super::landing::restore_pending(&self.db, &target_fingerprint)
            .context("file operation=restore_pending")?;
        let target = self
            .current_target()
            .await?
            .ok_or_else(|| anyhow!(SyncError::BackendUnavailable))?;
        if target.target_fingerprint != target_fingerprint {
            anyhow::bail!(SyncError::TargetChanged);
        }
        Ok(target)
    }

    async fn checked_backend(
        &self,
        ready: &FileTarget,
    ) -> Result<tokio::sync::MutexGuard<'_, Box<dyn AttachmentBackend>>> {
        let backend = self.backend().await;
        if !backend.is_enabled() || backend.name() != ready.backend_kind {
            return Err(prepare_error(
                PrepareAttachmentErrorKind::BackendUnavailable,
                "文件同步后端已变化",
            ));
        }
        let fingerprint = backend.configuration_fingerprint().await?;
        if fingerprint != ready.target_fingerprint {
            return Err(prepare_error(
                PrepareAttachmentErrorKind::BackendUnavailable,
                "文件同步后端配置已变化",
            ));
        }
        Ok(backend)
    }

    pub(crate) fn setup_pending(&self) -> Result<bool> {
        let backend = self
            .backend
            .try_lock()
            .map_err(|_| anyhow!(SyncError::Busy))?;
        Ok(backend.is_enabled() && backend.name() == "webdav" && self.db.webdav_setup_pending()?)
    }

    pub(crate) async fn backend(&self) -> tokio::sync::MutexGuard<'_, Box<dyn AttachmentBackend>> {
        self.backend.lock().await
    }

    /// Check local confirmation and import unambiguous legacy auxiliary state.
    pub(crate) async fn preflight(&self) -> FilePreflight {
        let backend = self.backend().await;
        if !backend.is_enabled() {
            return FilePreflight::BackendDisabled;
        }

        if backend.name() == "webdav" {
            match self.db.webdav_setup_pending() {
                Ok(true) => {
                    return FilePreflight::InitializationRequired;
                }
                Err(error) => {
                    error!("File preflight failed: {}", error_message(&error));
                    return FilePreflight::Error(format!("{error:#}"));
                }
                Ok(false) => {}
            }
        }

        let target = match backend.configuration_fingerprint().await {
            Ok(target) => target,
            Err(error) => {
                error!("File preflight failed: {}", error_message(&error));
                return FilePreflight::Error(format!("{error:#}"));
            }
        };
        let prepared = async {
            self.db.set_sync_meta("active_file_target", &target)?;
            if !self.db.file_target_confirmed(&target)? {
                self.import_legacy_target(backend.as_ref(), &target).await?;
            }
            Ok::<bool, anyhow::Error>(self.db.file_target_confirmed(&target)?)
        }
        .await;
        match prepared {
            Ok(true) => FilePreflight::Ready {
                target_fingerprint: target,
            },
            Ok(false) => FilePreflight::InitializationRequired,
            Err(error) => {
                error!(
                    "File preflight target state failed: {}",
                    error_details(&error)
                );
                FilePreflight::Error(format!("{error:#}"))
            }
        }
    }

    /// Existing local files keep their location. New downloads are stored in the attachment root.
    fn download_target(
        &self,
        attachment_id: &str,
        file_name: &str,
        known_path: &str,
        baseline: Option<&AttachmentFileBaseline>,
    ) -> Result<PathBuf> {
        let key = models::file_sync::object_key_from_attachment_id(attachment_id)
            .map_err(|error| anyhow!(error))?;
        let known = Path::new(known_path);
        if known.is_absolute() && classify_local_file(known) == LocalFileState::RegularFile {
            return Ok(known.to_path_buf());
        }
        let id = key
            .strip_prefix("objects/v1/")
            .ok_or_else(|| anyhow!(SyncError::LocalUnavailable))?;
        let root = self.file_manager.get_attachments_dir();
        if !root.is_absolute() {
            anyhow::bail!(SyncError::LocalUnavailable);
        }
        let name = match sanitize_file_name(file_name) {
            Ok(name) if name.len() <= 200 => name,
            _ => {
                let extension = file_name
                    .rsplit_once('.')
                    .map(|(_, extension)| extension)
                    .filter(|extension| {
                        !extension.is_empty()
                            && extension.len() <= 16
                            && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
                    });
                match extension {
                    Some(extension) => format!("{id}.{extension}"),
                    None => id.to_string(),
                }
            }
        };
        let candidate = root.join(&name);
        if !candidate.exists() {
            return Ok(candidate);
        }
        if let Some(baseline) = baseline
            && self.download_candidate_matches(&candidate, attachment_id, baseline)?
        {
            return Ok(candidate);
        }

        // Keep an unrelated or unverified same-name file intact. A UUID suffix gives this
        // attachment a stable flat-root destination without overwriting that file.
        let unique_name = unique_download_file_name(id, &name);
        let unique_target = root.join(unique_name);
        if !unique_target.exists() {
            return Ok(unique_target);
        }
        if let Some(baseline) = baseline
            && self.download_candidate_matches(&unique_target, attachment_id, baseline)?
        {
            return Ok(unique_target);
        }
        anyhow::bail!(SyncError::LocalUnavailable)
    }

    fn download_candidate_matches(
        &self,
        candidate: &Path,
        attachment_id: &str,
        baseline: &AttachmentFileBaseline,
    ) -> Result<bool> {
        let owner = self
            .db
            .get_attachment_by_file_path(&candidate.to_string_lossy())?;
        Ok(owner.as_ref().is_none_or(|owner| owner.id == attachment_id)
            && classify_local_file(candidate) == LocalFileState::RegularFile
            && compute_file_hash(candidate)? == baseline.local_sha256)
    }

    /// 执行一轮完整的文件资料库同步。
    ///
    /// 依据本地有效记录和文件基线执行，不依赖 MySQL 同步结果。
    pub(crate) async fn sync_file_round(&self, run_id: &str) -> Result<FileRoundSummary> {
        self.sync_file_round_for(None, run_id).await
    }

    async fn sync_file_round_for(
        &self,
        only_attachment: Option<&str>,
        run_id: &str,
    ) -> Result<FileRoundSummary> {
        let preflight = self.preflight().await;
        let target_fingerprint = match &preflight {
            FilePreflight::Ready { target_fingerprint } => target_fingerprint.clone(),
            _ => {
                return Ok(FileRoundSummary {
                    failure: match &preflight {
                        FilePreflight::Error(error) => Some(super::error::failure(
                            "file",
                            &anyhow::anyhow!(error.clone()),
                        )),
                        _ => None,
                    },
                    problems: Vec::new(),
                    preflight,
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
                });
            }
        };

        super::landing::restore_pending(&self.db, &target_fingerprint)?;
        let backend = self.backend().await;
        let backend_name = backend.name().to_string();
        let remote_entries = backend
            .list_objects()
            .await
            .with_context(|| format!("file operation=list_objects backend={}", backend.name()))?;
        drop(backend);

        let remote_objects: HashMap<String, String> = remote_entries
            .into_iter()
            .map(|e| (e.object_key, e.remote_version))
            .collect();

        // One metadata snapshot feeds planning, conflict gating, and execution.
        let snapshots: Vec<_> = self
            .db
            .attachment_sync_snapshots()
            .context("file operation=read_attachment_snapshots")?
            .into_iter()
            .filter(|snapshot| only_attachment.is_none_or(|id| snapshot.id == id))
            .collect();
        let mut baselines = HashMap::new();
        for att in &snapshots {
            if let Some(b) = self
                .db
                .get_attachment_file_baseline(&att.id, &target_fingerprint)
                .with_context(|| format!("file operation=read_baseline attachment_id={}", att.id))?
            {
                baselines.insert(att.id.clone(), b);
            }
        }
        // 3. 元数据冲突仅阻挡相关附件。
        let conflicts = self
            .db
            .list_sync_conflicts()
            .context("file operation=read_metadata_conflicts")?;
        let mut blocked: std::collections::HashSet<String> = snapshots
            .iter()
            .filter(|attachment| {
                conflicts.iter().any(|conflict| {
                    (conflict.entity_type == "attachments" && conflict.entity_id == attachment.id)
                        || (conflict.entity_type == "literatures"
                            && conflict.entity_id == attachment.literature_id)
                })
            })
            .map(|attachment| attachment.id.clone())
            .collect();
        let file_conflicts = self
            .db
            .list_file_conflicts(&target_fingerprint)
            .context("file operation=read_file_conflicts")?;
        blocked.extend(
            file_conflicts
                .iter()
                .filter(|conflict| conflict.reason == "recovery_required")
                .map(|conflict| conflict.attachment_id.clone()),
        );
        let content_conflicts: std::collections::HashSet<_> = file_conflicts
            .iter()
            .filter(|conflict| {
                matches!(
                    conflict.reason.as_str(),
                    "file_conflict" | "unknown_divergence"
                )
            })
            .map(|conflict| conflict.attachment_id.as_str())
            .collect();
        blocked.extend(
            snapshots
                .iter()
                .filter(|snapshot| {
                    !snapshot.is_deleted
                        && snapshot.literature_deleted == Some(false)
                        && content_conflicts.contains(snapshot.id.as_str())
                        && classify_local_file(&snapshot.file_path) == LocalFileState::RegularFile
                        && models::file_sync::object_key_from_attachment_id(&snapshot.id)
                            .is_ok_and(|key| remote_objects.contains_key(&key))
                })
                .map(|snapshot| snapshot.id.clone()),
        );
        let plans = plan_file_actions(&snapshots, &baselines, &remote_objects, &blocked);

        let mut uploaded = 0;
        let mut downloaded = 0;
        let mut deleted = 0;
        let mut skipped = 0;
        let mut waiting = 0;
        let mut failed = 0;
        let mut failure = None;
        let mut conflicts = 0;
        let mut unknown_divergence = 0;
        let mut pending_download = 0;
        let mut unrecoverable_missing = 0;
        let mut problems = Vec::new();

        let snapshots_by_id: HashMap<_, _> = snapshots
            .iter()
            .map(|snapshot| (snapshot.id.as_str(), snapshot))
            .collect();
        // 4. 执行动作；普通 UI 编辑也可能改变记录，因此逐次核验。
        for plan in plans {
            let attachment_id = match &plan {
                FileActionPlan::Upload { attachment_id, .. }
                | FileActionPlan::UpdateObject { attachment_id, .. }
                | FileActionPlan::Download { attachment_id, .. }
                | FileActionPlan::Delete { attachment_id, .. }
                | FileActionPlan::UnrecoverableMissing { attachment_id, .. }
                | FileActionPlan::MetadataConflict { attachment_id, .. }
                | FileActionPlan::InvalidMetadata { attachment_id, .. }
                | FileActionPlan::LocalUnavailable { attachment_id, .. }
                | FileActionPlan::ClearBaseline { attachment_id, .. }
                | FileActionPlan::Skip { attachment_id, .. }
                | FileActionPlan::FileConflict { attachment_id, .. }
                | FileActionPlan::UnknownVersionDivergence { attachment_id, .. } => attachment_id,
            };
            let Some(expected) = snapshots_by_id.get(attachment_id.as_str()) else {
                waiting += 1;
                continue;
            };
            let record_context = || {
                format!(
                    "[Sync][run={run_id}][stage=transfer] backend={backend_name} target={target_fingerprint} attachment_id={} literature_id={} local_path={}",
                    expected.id,
                    expected.literature_id,
                    error_message(&expected.file_path)
                )
            };
            let current = self
                .db
                .attachment_sync_snapshot(attachment_id)
                .with_context(|| format!("{} operation=read_current_snapshot", record_context()))?;
            if !matches!(current.as_ref(), Some(current)
                if expected.version == current.version && expected.is_deleted == current.is_deleted && expected.file_path == current.file_path && expected.literature_id == current.literature_id && expected.literature_deleted == current.literature_deleted)
            {
                waiting += 1;
                continue;
            }
            match plan {
                FileActionPlan::Upload {
                    attachment_id,
                    object_key,
                    local_path,
                } => {
                    let local_sha256 = match compute_file_hash(&local_path) {
                        Ok(h) => h,
                        Err(e) => {
                            error!(
                                "存储管理: [UploadObject] 读取本地哈希失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("transfer", &anyhow::anyhow!(e))
                            });
                            failed += 1;
                            continue;
                        }
                    };
                    let backend = self.backend().await;
                    match backend
                        .upload_object_if_absent(object_key.clone(), local_path.clone())
                        .await
                    {
                        Ok(UploadObjectResult::Created(remote_version)) => {
                            match commit_attachment_success(
                                &self.db,
                                &target_fingerprint,
                                &object_key,
                                &remote_version,
                                &local_sha256,
                                &expected.file_path,
                                &AttachmentFileGuard {
                                    attachment_id: expected.id.clone(),
                                    version: expected.version,
                                    file_path: expected.file_path.clone(),
                                },
                                true,
                            ) {
                                Ok(()) => {
                                    super::landing::acknowledge_retained(
                                        &self.db,
                                        &attachment_id,
                                        &target_fingerprint,
                                    )?;
                                    uploaded += 1;
                                }
                                Err(e)
                                    if e.downcast_ref::<SyncError>()
                                        == Some(&SyncError::LocalChanged) =>
                                {
                                    warn!(
                                        "存储管理: [UploadObject] 本地文件在上传过程中变化，不推进 baseline"
                                    );
                                    waiting += 1;
                                }
                                Err(e) => {
                                    error!(
                                        "存储管理: [UploadObject] 写入 baseline 失败 {}: {}",
                                        record_context(),
                                        error_message(&e)
                                    );
                                    failure.get_or_insert_with(|| {
                                        super::error::failure("transfer", &anyhow::anyhow!(e))
                                    });
                                    failed += 1;
                                }
                            }
                        }
                        Ok(UploadObjectResult::AlreadyExists) => {
                            info!("存储管理: [UploadObject] 远端已存在同名对象，保护本地");
                            skipped += 1;
                        }
                        Err(e) => {
                            error!(
                                "存储管理: [UploadObject] 上传失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("transfer", &anyhow::anyhow!(e))
                            });
                            failed += 1;
                        }
                    }
                }
                FileActionPlan::UpdateObject {
                    attachment_id,
                    object_key,
                    local_path,
                    expected_remote_version,
                    local_sha256,
                } => {
                    // baseline 只记录实际上传字节：上传前后哈希必须一致
                    let hash_before = match compute_file_hash(&local_path) {
                        Ok(h) => h,
                        Err(e) => {
                            error!(
                                "存储管理: [UpdateObject] 读取本地哈希失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("transfer", &anyhow::anyhow!(e))
                            });
                            failed += 1;
                            continue;
                        }
                    };
                    if hash_before != local_sha256 {
                        // 规划后本地又变化：不推进 baseline，保留下一轮
                        info!("存储管理: [UpdateObject] 本地内容在规划后变化，跳过本轮更新");
                        waiting += 1;
                        continue;
                    }
                    let backend = self.backend().await;
                    match backend
                        .update_object_if_version(
                            object_key.clone(),
                            local_path.clone(),
                            expected_remote_version.clone(),
                        )
                        .await
                    {
                        Ok(UpdateObjectResult::Updated(new_remote_version)) => {
                            match commit_attachment_success(
                                &self.db,
                                &target_fingerprint,
                                &object_key,
                                &new_remote_version,
                                &hash_before,
                                &expected.file_path,
                                &AttachmentFileGuard {
                                    attachment_id: expected.id.clone(),
                                    version: expected.version,
                                    file_path: expected.file_path.clone(),
                                },
                                true,
                            ) {
                                Ok(()) => {
                                    super::landing::acknowledge_retained(
                                        &self.db,
                                        &attachment_id,
                                        &target_fingerprint,
                                    )?;
                                    uploaded += 1;
                                }
                                Err(e)
                                    if e.downcast_ref::<SyncError>()
                                        == Some(&SyncError::LocalChanged) =>
                                {
                                    warn!(
                                        "存储管理: [UpdateObject] 本地文件在上传过程中变化，不推进 baseline"
                                    );
                                    waiting += 1;
                                }
                                Err(e) => {
                                    error!(
                                        "存储管理: [UpdateObject] 写入 baseline 失败 {}: {}",
                                        record_context(),
                                        error_message(&e)
                                    );
                                    failure.get_or_insert_with(|| {
                                        super::error::failure("transfer", &anyhow::anyhow!(e))
                                    });
                                    failed += 1;
                                }
                            }
                        }
                        Ok(UpdateObjectResult::VersionConflict) => {
                            let conflict = AttachmentFileConflict {
                                attachment_id: attachment_id.clone(),
                                target_fingerprint: target_fingerprint.clone(),
                                object_key: object_key.clone(),
                                remote_version: expected_remote_version.clone(),
                                local_sha256: hash_before.clone(),
                                reason: "file_conflict".to_string(),
                                created_at: chrono::Utc::now().timestamp(),
                            };
                            if let Err(e) = self.db.upsert_file_conflict(&conflict) {
                                error!(
                                    "存储管理: [UpdateObject] 写入冲突失败 {}: {}",
                                    record_context(),
                                    error_message(&e)
                                );
                                failure.get_or_insert_with(|| {
                                    super::error::failure("transfer", &anyhow::anyhow!(e))
                                });
                                failed += 1;
                            } else {
                                conflicts += 1;
                            }
                        }
                        Ok(UpdateObjectResult::Unsupported) => {
                            error!(
                                "{} operation=update_object unsupported: zero writes",
                                record_context()
                            );
                            failed += 1;
                        }
                        Err(e) => {
                            error!(
                                "存储管理: [UpdateObject] 条件更新失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("transfer", &anyhow::anyhow!(e))
                            });
                            failed += 1;
                        }
                    }
                }
                FileActionPlan::Download {
                    attachment_id,
                    object_key,
                    target_file_name,
                    expected_local_hash,
                    local_file_cache,
                    adopt_baseline,
                } => {
                    // list 观察到的远端版本（本轮开始时）
                    let list_observed_version =
                        remote_objects.get(&object_key).cloned().unwrap_or_default();
                    // 按需下载模式：仅登记而不实际写入文件
                    if self.is_on_demand() && !adopt_baseline {
                        if let Some(cache) = &local_file_cache
                            && !persist_planned_cache(&self.db, expected, cache)?
                        {
                            waiting += 1;
                            continue;
                        }
                        let pending = AttachmentPendingDownload {
                            attachment_id: attachment_id.clone(),
                            target_fingerprint: target_fingerprint.clone(),
                            object_key: object_key.clone(),
                            remote_version: list_observed_version.clone(),
                            created_at: chrono::Utc::now().timestamp(),
                        };
                        if let Err(e) = self.db.register_attachment_download(
                            &pending,
                            &AttachmentFileGuard {
                                attachment_id: expected.id.clone(),
                                version: expected.version,
                                file_path: expected.file_path.clone(),
                            },
                        ) {
                            error!(
                                "存储管理: [PendingDownload] 写入数据库失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("transfer", &anyhow::anyhow!(e))
                            });
                            failed += 1;
                        } else {
                            super::landing::acknowledge_retained(
                                &self.db,
                                &attachment_id,
                                &target_fingerprint,
                            )?;
                            pending_download += 1;
                        }
                        continue;
                    }

                    let known_path = expected.file_path.as_str();
                    let target_path = if expected_local_hash.is_some() {
                        PathBuf::from(known_path)
                    } else {
                        match self.download_target(
                            &attachment_id,
                            &target_file_name,
                            known_path,
                            baselines.get(&attachment_id),
                        ) {
                            Ok(path) => path,
                            Err(error) => {
                                error!(
                                    "Attachment download target failed {}: {}",
                                    record_context(),
                                    error_message(&error)
                                );
                                failure.get_or_insert_with(|| {
                                    super::error::failure("transfer", &anyhow::anyhow!(error))
                                });
                                failed += 1;
                                continue;
                            }
                        }
                    };
                    if crate::pdf::document_is_open(&target_path)? {
                        self.db
                            .upsert_pending_download(&AttachmentPendingDownload {
                                attachment_id: attachment_id.clone(),
                                target_fingerprint: target_fingerprint.clone(),
                                object_key: object_key.clone(),
                                remote_version: list_observed_version.clone(),
                                created_at: chrono::Utc::now().timestamp(),
                            })?;
                        waiting += 1;
                        continue;
                    }
                    let temp_path = download_temp_path(&target_path)?;
                    let expected_target_hash = expected_local_hash;

                    let backend = self.backend().await;
                    match backend
                        .download_object(object_key.clone(), temp_path.clone())
                        .await
                    {
                        Ok(Some(downloaded_version)) => {
                            match self
                                .land_downloaded_object(LandingRequest {
                                    attachment_id: attachment_id.clone(),
                                    target_fingerprint: target_fingerprint.clone(),
                                    object_key: object_key.clone(),
                                    temporary: temp_path,
                                    target: target_path,
                                    observed_version: list_observed_version,
                                    downloaded_version,
                                    expected_hash: expected_target_hash,
                                    expected: AttachmentFileGuard {
                                        attachment_id: attachment_id.clone(),
                                        version: expected.version,
                                        file_path: expected.file_path.clone(),
                                    },
                                    compare_only: adopt_baseline,
                                    user_confirmed: false,
                                })
                                .await
                            {
                                outcome @ (SafeDownloadLandOutcome::Replaced
                                | SafeDownloadLandOutcome::AdoptedExisting) => {
                                    super::landing::acknowledge_retained(
                                        &self.db,
                                        &attachment_id,
                                        &target_fingerprint,
                                    )?;
                                    if outcome == SafeDownloadLandOutcome::Replaced {
                                        downloaded += 1;
                                    } else {
                                        skipped += 1;
                                    }
                                }
                                SafeDownloadLandOutcome::Deferred => waiting += 1,
                                outcome @ (SafeDownloadLandOutcome::VersionMismatch
                                | SafeDownloadLandOutcome::Failed
                                | SafeDownloadLandOutcome::BaselineWriteFailed) => {
                                    error!(
                                        "{} operation=download_landing outcome={outcome:?}",
                                        record_context()
                                    );
                                    failed += 1;
                                }
                                SafeDownloadLandOutcome::Conflict => conflicts += 1,
                                SafeDownloadLandOutcome::UnknownDivergence => {
                                    unknown_divergence += 1
                                }
                            }
                        }
                        Ok(None) => {
                            let _ = tokio::fs::remove_file(&temp_path).await;
                            if classify_local_file(&expected.file_path) == LocalFileState::Missing {
                                self.db.clear_attachment_content_conflicts(
                                    &expected.id,
                                    &target_fingerprint,
                                    expected,
                                )?;
                                super::landing::acknowledge_retained(
                                    &self.db,
                                    &expected.id,
                                    &target_fingerprint,
                                )?;
                                unrecoverable_missing += 1;
                                problems.push(file_problem(
                                    expected,
                                    AttachmentFileProblemKind::Missing,
                                    &target_fingerprint,
                                ));
                            } else {
                                waiting += 1;
                            }
                        }
                        Err(e) => {
                            error!(
                                "存储管理: [DownloadObject] 下载失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("download", &anyhow::anyhow!(e))
                            });
                            let _ = tokio::fs::remove_file(&temp_path).await;
                            failed += 1;
                        }
                    }
                }
                FileActionPlan::FileConflict {
                    attachment_id,
                    object_key,
                    remote_version,
                    local_sha256,
                } => {
                    // 记录冲突
                    let conflict = AttachmentFileConflict {
                        attachment_id: attachment_id.clone(),
                        target_fingerprint: target_fingerprint.clone(),
                        object_key: object_key.clone(),
                        remote_version: remote_version.clone(),
                        local_sha256: local_sha256.clone(),
                        reason: "file_conflict".to_string(),
                        created_at: chrono::Utc::now().timestamp(),
                    };
                    if let Err(e) = self.db.upsert_file_conflict(&conflict) {
                        error!(
                            "存储管理: [FileConflict] 写入数据库失败 {}: {}",
                            record_context(),
                            error_message(&e)
                        );
                        failure.get_or_insert_with(|| {
                            super::error::failure("transfer", &anyhow::anyhow!(e))
                        });
                        failed += 1;
                    } else {
                        conflicts += 1;
                    }
                }
                FileActionPlan::UnknownVersionDivergence {
                    attachment_id,
                    object_key,
                    remote_version,
                    local_sha256,
                } => {
                    // 记录未知版本分歧
                    let conflict = AttachmentFileConflict {
                        attachment_id: attachment_id.clone(),
                        target_fingerprint: target_fingerprint.clone(),
                        object_key: object_key.clone(),
                        remote_version: remote_version.clone(),
                        local_sha256: local_sha256.clone(),
                        reason: "unknown_divergence".to_string(),
                        created_at: chrono::Utc::now().timestamp(),
                    };
                    if let Err(e) = self.db.upsert_file_conflict(&conflict) {
                        error!(
                            "存储管理: [UnknownVersionDivergence] 写入数据库失败 {}: {}",
                            record_context(),
                            error_message(&e)
                        );
                        failure.get_or_insert_with(|| {
                            super::error::failure("transfer", &anyhow::anyhow!(e))
                        });
                        failed += 1;
                    } else {
                        unknown_divergence += 1;
                    }
                }
                FileActionPlan::Delete {
                    attachment_id,
                    object_key,
                    expected_remote_version,
                } => {
                    let backend = self.backend().await;
                    match backend
                        .delete_object(object_key.clone(), expected_remote_version.clone())
                        .await
                    {
                        Ok(DeleteObjectResult::Deleted) | Ok(DeleteObjectResult::AlreadyAbsent) => {
                            match self.db.apply_successful_delete(
                                &attachment_id,
                                &target_fingerprint,
                                expected,
                            ) {
                                Ok(()) => {
                                    super::landing::acknowledge_retained(
                                        &self.db,
                                        &attachment_id,
                                        &target_fingerprint,
                                    )?;
                                    deleted += 1;
                                }
                                Err(e) => {
                                    error!(
                                        "存储管理: [DeleteObject] 删除 baseline 失败 {}: {}",
                                        record_context(),
                                        error_message(&e)
                                    );
                                    failure.get_or_insert_with(|| {
                                        super::error::failure("transfer", &anyhow::anyhow!(e))
                                    });
                                    failed += 1;
                                }
                            }
                        }
                        Ok(DeleteObjectResult::VersionConflict) => {
                            waiting += 1;
                        }
                        Ok(DeleteObjectResult::Unsupported) => {
                            error!(
                                "{} operation=delete_object unsupported: zero writes",
                                record_context()
                            );
                            failed += 1;
                        }
                        Err(e) => {
                            error!(
                                "存储管理: [DeleteObject] 删除失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("transfer", &anyhow::anyhow!(e))
                            });
                            failed += 1;
                        }
                    }
                }
                FileActionPlan::ClearBaseline { attachment_id } => {
                    match self.db.apply_successful_delete(
                        &attachment_id,
                        &target_fingerprint,
                        expected,
                    ) {
                        Ok(()) => {
                            super::landing::acknowledge_retained(
                                &self.db,
                                &attachment_id,
                                &target_fingerprint,
                            )?;
                            skipped += 1;
                        }
                        Err(e) => {
                            error!(
                                "存储管理: [ClearBaseline] 清除 baseline 失败 {}: {}",
                                record_context(),
                                error_message(&e)
                            );
                            failure.get_or_insert_with(|| {
                                super::error::failure("transfer", &anyhow::anyhow!(e))
                            });
                            failed += 1;
                        }
                    }
                }
                FileActionPlan::UnrecoverableMissing { .. } => {
                    self.db.clear_attachment_content_conflicts(
                        &expected.id,
                        &target_fingerprint,
                        expected,
                    )?;
                    super::landing::acknowledge_retained(
                        &self.db,
                        &expected.id,
                        &target_fingerprint,
                    )?;
                    unrecoverable_missing += 1;
                    problems.push(file_problem(
                        expected,
                        AttachmentFileProblemKind::Missing,
                        &target_fingerprint,
                    ));
                }
                FileActionPlan::InvalidMetadata { .. } => {
                    failed += 1;
                    problems.push(file_problem(
                        expected,
                        AttachmentFileProblemKind::InvalidMetadata,
                        &target_fingerprint,
                    ));
                }
                FileActionPlan::LocalUnavailable { .. } => {
                    failed += 1;
                    problems.push(file_problem(
                        expected,
                        AttachmentFileProblemKind::LocalUnavailable,
                        &target_fingerprint,
                    ));
                }
                FileActionPlan::MetadataConflict { .. } => {
                    waiting += 1;
                }
                FileActionPlan::Skip {
                    local_file_cache, ..
                } => {
                    if let Some(cache) = local_file_cache
                        && !persist_planned_cache(&self.db, expected, &cache)?
                    {
                        waiting += 1;
                        continue;
                    }
                    skipped += 1;
                }
            }
        }

        Ok(FileRoundSummary {
            failure,
            preflight,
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
            problems,
        })
    }

    /// 统一按需准备附件（打开前即时恢复单一入口）
    ///
    /// 遵循严格恢复顺序：
    /// 1. 读取 Attachment；tombstone 立即返回明确错误；
    /// 2. 本地若是有效普通文件直接快速返回，不访问远端；
    /// 3. preflight 检查确认 Ready；
    /// 4. 远端 list_objects 严格校验，失败立即停止；
    /// 5. 校验 object_key 唯一对象及 remote_version 非空；
    /// 6. 核对当前库 pending download；
    /// 7. 在下载前尝试本地标准目录路径修复（匹配既有本机哈希基线）；
    /// 8. 下载至附件目录唯一受控 temp 文件，严格校验返回版本；
    /// 9. 完整计算 temp SHA-256 哈希；
    /// 10. 原子替换前再次复核目标路径状态：若此时出现普通文件绝不覆盖，进行内容比对或记录未知分歧；
    /// 11. 原子落地文件后更新 SQLite baseline 及 Attachment，成功后删除当前库 pending。
    pub(crate) async fn prepare_attachment_for_open(
        &self,
        attachment_id: &str,
    ) -> Result<PreparedAttachment> {
        let att = self.db.get_attachment(attachment_id)?.ok_or_else(|| {
            prepare_error(PrepareAttachmentErrorKind::InvalidState, "附件记录不存在")
        })?;

        if self
            .db
            .attachment_sync_snapshot(attachment_id)?
            .is_none_or(|snapshot| {
                snapshot.is_deleted || snapshot.literature_deleted != Some(false)
            })
        {
            return Err(prepare_error(
                PrepareAttachmentErrorKind::InvalidState,
                "附件已标记删除",
            ));
        }

        if Path::new(&att.file_path).is_absolute()
            && classify_local_file(&att.file_path) == LocalFileState::RegularFile
        {
            let issue = self.sync_issue_for_active_target(attachment_id);
            return Ok(PreparedAttachment {
                attachment_id: attachment_id.to_string(),
                local_path: PathBuf::from(att.file_path),
                issue,
            });
        }

        let ready = self.ready_target().await?;
        let target_fingerprint = ready.target_fingerprint.clone();
        let object_key = models::file_sync::object_key_from_attachment_id(attachment_id)
            .map_err(|_| prepare_error(PrepareAttachmentErrorKind::InvalidState, "无效对象键"))?;

        let backend = self.checked_backend(&ready).await?;
        let remote_entries = backend.list_objects().await.map_err(|error| {
            error!(
                "[AttachmentOpen][stage=remote_index_fetch] attachment_id={} {}",
                attachment_id,
                error_details(&error)
            );
            prepare_error(
                PrepareAttachmentErrorKind::BackendUnavailable,
                "远端清单读取失败",
            )
        })?;
        drop(backend);

        let mut matched_entries = remote_entries
            .into_iter()
            .filter(|entry| entry.object_key == object_key);
        let remote_entry = matched_entries.next().ok_or_else(|| {
            warn!(
                "[AttachmentOpen][stage=remote_index_fetch] attachment_id={} event=remote_object_missing",
                attachment_id
            );
            prepare_error(
                PrepareAttachmentErrorKind::UnrecoverableMissing,
                "远端对象不存在，文件无法恢复",
            )
        })?;
        if matched_entries.next().is_some() {
            return Err(prepare_error(
                PrepareAttachmentErrorKind::InvalidState,
                "远端清单包含重复对象",
            ));
        }

        if remote_entry.remote_version.is_empty() {
            return Err(prepare_error(
                PrepareAttachmentErrorKind::InvalidState,
                "远端对象版本为空，无法恢复",
            ));
        }

        if let Some(pending) = self
            .db
            .get_pending_download(attachment_id, &target_fingerprint)?
        {
            if pending.object_key != object_key {
                return Err(prepare_error(
                    PrepareAttachmentErrorKind::InvalidState,
                    "按需下载记录对象键不一致，本地状态损坏",
                ));
            }
            if pending.remote_version != remote_entry.remote_version {
                self.db
                    .upsert_pending_download(&AttachmentPendingDownload {
                        attachment_id: attachment_id.to_string(),
                        target_fingerprint: target_fingerprint.clone(),
                        object_key: object_key.clone(),
                        remote_version: remote_entry.remote_version.clone(),
                        created_at: chrono::Utc::now().timestamp(),
                    })?;
            }
        }

        if self
            .db
            .get_attachment_file_conflicts(attachment_id, &target_fingerprint)?
            .iter()
            .any(|conflict| conflict.reason == "recovery_required")
        {
            return Err(prepare_error(
                PrepareAttachmentErrorKind::Conflict,
                "存在未完成的文件恢复，已保留现场，请检查恢复目录",
            ));
        }
        let baseline_opt = self
            .db
            .get_attachment_file_baseline(attachment_id, &target_fingerprint)?;
        let target_path = self
            .download_target(
                attachment_id,
                &att.file_name,
                &att.file_path,
                baseline_opt.as_ref(),
            )
            .map_err(|_| {
                prepare_error(
                    PrepareAttachmentErrorKind::LocalWrite,
                    "无法创建本机附件下载位置",
                )
            })?;
        let mut expected_replace_hash: Option<String> = None;

        if classify_local_file(&target_path) == LocalFileState::RegularFile {
            let candidate_owned = target_path.clone();
            let candidate_hash =
                tokio::task::spawn_blocking(move || compute_file_hash(&candidate_owned))
                    .await
                    .map_err(|_| {
                        prepare_error(
                            PrepareAttachmentErrorKind::LocalWrite,
                            "本地文件哈希任务失败",
                        )
                    })?
                    .map_err(|_| {
                        prepare_error(PrepareAttachmentErrorKind::LocalWrite, "本地文件哈希失败")
                    })?;

            if let Some(baseline) = baseline_opt.as_ref() {
                if baseline.local_sha256 != candidate_hash {
                    let reason = if baseline.remote_version == remote_entry.remote_version {
                        "unknown_divergence"
                    } else {
                        "file_conflict"
                    };
                    self.db.upsert_file_conflict(&AttachmentFileConflict {
                        attachment_id: attachment_id.to_string(),
                        target_fingerprint: target_fingerprint.clone(),
                        object_key: object_key.clone(),
                        remote_version: remote_entry.remote_version.clone(),
                        local_sha256: candidate_hash,
                        reason: reason.to_string(),
                        created_at: chrono::Utc::now().timestamp(),
                    })?;
                    return Err(prepare_error(
                        PrepareAttachmentErrorKind::Conflict,
                        "本地文件与当前基线不一致，已阻止自动恢复",
                    ));
                }

                if baseline.remote_version == remote_entry.remote_version {
                    let target_str = target_path.to_string_lossy().to_string();
                    commit_attachment_success(
                        &self.db,
                        &target_fingerprint,
                        &object_key,
                        &remote_entry.remote_version,
                        &candidate_hash,
                        &target_str,
                        &attachment_guard(&att),
                        false,
                    )?;
                    (self.notify_ui)();
                    return Ok(PreparedAttachment {
                        attachment_id: attachment_id.to_string(),
                        local_path: target_path,
                        issue: None,
                    });
                }

                expected_replace_hash = Some(candidate_hash);
            }
        }

        let temp_path = download_temp_path(&target_path)?;
        let backend = self.checked_backend(&ready).await?;
        (self.notify_download_started)();
        let downloaded_version = match backend
            .download_object(object_key.clone(), temp_path.clone())
            .await
        {
            Ok(Some(v)) => v,
            Ok(None) => {
                let _ = tokio::fs::remove_file(&temp_path).await;
                warn!(
                    "[AttachmentOpen][stage=download] attachment_id={} event=remote_object_missing",
                    attachment_id
                );
                return Err(prepare_error(
                    PrepareAttachmentErrorKind::UnrecoverableMissing,
                    "远端对象不存在，文件无法恢复",
                ));
            }
            Err(error) => {
                let _ = tokio::fs::remove_file(&temp_path).await;
                error!(
                    "[AttachmentOpen][stage=download] attachment_id={} {}",
                    attachment_id,
                    error_details(&error)
                );
                return Err(prepare_error(
                    PrepareAttachmentErrorKind::BackendUnavailable,
                    "下载远端对象失败",
                ));
            }
        };
        drop(backend);

        // FILE-002: 与常规轮次共用安全落地
        match self
            .land_downloaded_object(LandingRequest {
                attachment_id: attachment_id.into(),
                target_fingerprint: target_fingerprint.clone(),
                object_key,
                temporary: temp_path,
                target: target_path.clone(),
                observed_version: remote_entry.remote_version,
                downloaded_version,
                expected_hash: expected_replace_hash,
                expected: attachment_guard(&att),
                compare_only: false,
                user_confirmed: false,
            })
            .await
        {
            SafeDownloadLandOutcome::Replaced | SafeDownloadLandOutcome::AdoptedExisting => {
                info!(
                    "[AttachmentOpen][stage=download] attachment_id={} event=complete",
                    attachment_id
                );
                (self.notify_ui)();
                Ok(PreparedAttachment {
                    attachment_id: attachment_id.to_string(),
                    local_path: target_path,
                    issue: None,
                })
            }
            SafeDownloadLandOutcome::Deferred => Err(prepare_error(
                PrepareAttachmentErrorKind::Conflict,
                "PDF 正在阅读，更新已保留，请关闭文档后重试",
            )),
            SafeDownloadLandOutcome::VersionMismatch => Err(prepare_error(
                PrepareAttachmentErrorKind::InvalidState,
                "下载版本与远端清单不一致或版本为空，拒绝采用",
            )),
            SafeDownloadLandOutcome::Conflict => Err(prepare_error(
                PrepareAttachmentErrorKind::Conflict,
                "本地文件在下载期间出现且内容不一致，已阻止覆盖",
            )),
            SafeDownloadLandOutcome::UnknownDivergence => Err(prepare_error(
                PrepareAttachmentErrorKind::Conflict,
                "目标路径状态或内容不确定，已阻止覆盖",
            )),
            SafeDownloadLandOutcome::Failed => Err(prepare_error(
                PrepareAttachmentErrorKind::LocalWrite,
                "下载落地失败",
            )),
            SafeDownloadLandOutcome::BaselineWriteFailed => Err(prepare_error(
                PrepareAttachmentErrorKind::LocalWrite,
                "文件已落地但基线写入失败，状态待恢复",
            )),
        }
    }

    /// Shared guarded landing for ordinary downloads, recovery and explicit remote adoption.
    /// Native moves never overwrite; originals and incomplete operations remain recoverable.
    async fn land_downloaded_object(&self, request: LandingRequest) -> SafeDownloadLandOutcome {
        let db = self.db.clone();
        match tokio::task::spawn_blocking(move || {
            let target = request.target_fingerprint.clone();
            let attachment_id = request.attachment_id.clone();
            let result = super::landing::land(&db, request);
            if let Err(error) = &result {
                error!(
                    "[Sync][stage=landing] attachment_id={attachment_id} target={target} {}",
                    error_details(error)
                );
            }
            if result.is_err() || matches!(result, Ok(SafeDownloadLandOutcome::BaselineWriteFailed))
            {
                super::landing::restore_pending(&db, &target)
                    .context("file operation=restore_after_failed_landing")?;
                if result.is_err()
                    && db
                        .get_attachment_file_conflicts(&attachment_id, &target)?
                        .iter()
                        .any(|conflict| conflict.reason == "recovery_required")
                {
                    return Ok(SafeDownloadLandOutcome::Conflict);
                }
            }
            result
        })
        .await
        {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(error)) => {
                error!(
                    "Safe file landing failed, retained files require inspection: {}",
                    error_details(&error)
                );
                SafeDownloadLandOutcome::Failed
            }
            Err(error) => {
                error!("File landing task interrupted: {}", error_message(&error));
                SafeDownloadLandOutcome::Failed
            }
        }
    }

    /// 使用临时后端验证候选连接，不改变当前同步配置。
    pub(crate) async fn test_backend_config(
        &self,
        name: &str,
        config_json: &str,
    ) -> anyhow::Result<()> {
        info!("存储管理: [File] 正在测试后端配置 ({name})");
        let backend = file::create_backend(name, config_json);
        if !backend.is_enabled() {
            anyhow::bail!("后端未启用，请先填写配置");
        }
        let handle = RUNTIME.spawn(async move { backend.test_connection().await });
        handle.await.context("任务失败")?
    }

    /// 清空远端文件（仅限开发工具，严格顺序传播错误）
    ///
    /// 固定顺序：list_objects 成功 → 每项 delete_object 成功 → preflight Ready
    /// → reset_file_target_state 成功 → Ok。任一步骤失败立即返回 Error。
    pub(crate) async fn clear_remote_files(&self) -> anyhow::Result<()> {
        info!("存储管理: 开始清空远端文件 (开发工具)...");

        let backend = self.backend().await;
        if !backend.is_enabled() {
            return Err(anyhow!("后端未启用，无法清空远端文件"));
        }

        // 1. 列出所有远端对象，失败立即返回 Error（绝不当空列表处理）
        let entries = backend
            .list_objects()
            .await
            .context("列出远端对象失败，清空已中止")?;

        let total = entries.len();
        info!("存储管理: 发现 {total} 个远端对象待删除");

        // 2. 逐项删除，失败立即返回 Error
        for (i, entry) in entries.into_iter().enumerate() {
            debug!("存储管理: 正在删除远端对象 [{}/{}]", i + 1, total);
            match backend
                .delete_object(entry.object_key.clone(), entry.remote_version.clone())
                .await
                .context("删除远端对象失败，清空已中止")?
            {
                DeleteObjectResult::Deleted | DeleteObjectResult::AlreadyAbsent => {}
                DeleteObjectResult::VersionConflict => {
                    return Err(anyhow!(
                        "远端对象在清空期间版本变化，清空已中止: {}",
                        entry.object_key
                    ));
                }
                DeleteObjectResult::Unsupported => {
                    return Err(anyhow!(
                        "后端不支持条件删除，清空已中止: {}",
                        entry.object_key
                    ));
                }
            }
        }
        drop(backend);

        // 3. Preflight 确认 Ready 后清除本地 binding/baseline
        let preflight = self.preflight().await;
        match preflight {
            FilePreflight::Ready {
                target_fingerprint, ..
            } => {
                self.db
                    .reset_file_target_state(&target_fingerprint)
                    .context("删除本地资料库状态失败，清空已中止")?;
                info!("存储管理: 远端文件清空完成，共删除 {total} 个对象");
                Ok(())
            }
            other => Err(anyhow!("清空后 Preflight 未能确认 Ready 状态: {other:?}")),
        }
    }
}

/// 本地路径参与文件同步前的状态判定（私有辅助，不新增公共 API）
///
/// 只有 [`LocalFileState::RegularFile`] 才允许进入 Upload 或本地哈希比较；
/// 目录、异常符号链接、特殊文件、metadata 失败与哈希失败都不是“本地缺失”，
/// 必须按不确定状态保守处理，禁止触发上传、下载覆盖或 baseline 推进。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalFileState {
    /// 路径为空或明确不存在
    Missing,
    /// 存在且是普通文件
    RegularFile,
    /// 存在但不是普通文件（目录、异常符号链接、特殊文件等）
    NotRegularFile,
    /// metadata 读取失败，状态不确定
    Unknown,
}

/// 判定本地路径的文件状态。
///
/// 先用 `symlink_metadata` 确认目录项是否被占用，避免把异常符号链接
/// （目录项存在但目标不可达）误判为普通“本地缺失”。
fn classify_local_file(path_ref: impl AsRef<Path>) -> LocalFileState {
    let path = path_ref.as_ref();
    if path.as_os_str().is_empty() {
        return LocalFileState::Missing;
    }
    match std::fs::symlink_metadata(path) {
        Ok(_) => match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => LocalFileState::RegularFile,
            // 目标不是普通文件，或符号链接目标不可达
            Ok(_) | Err(_) => LocalFileState::NotRegularFile,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => LocalFileState::Missing,
        Err(_) => LocalFileState::Unknown,
    }
}

fn file_fingerprint(path: &Path) -> std::io::Result<(i64, i64, i64)> {
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(std::io::Error::other("附件不是普通文件"));
    }
    let modified = metadata
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| std::io::Error::other("附件修改时间早于 Unix epoch"))?;
    let size =
        i64::try_from(metadata.len()).map_err(|_| std::io::Error::other("附件大小超出范围"))?;
    let seconds = i64::try_from(modified.as_secs())
        .map_err(|_| std::io::Error::other("附件修改时间超出范围"))?;
    Ok((size, seconds, i64::from(modified.subsec_nanos())))
}

fn persist_planned_cache(
    db: &Database,
    snapshot: &AttachmentSyncSnapshot,
    cache: &LocalFileCache,
) -> Result<bool> {
    if !file_fingerprint(Path::new(&snapshot.file_path)).is_ok_and(|fingerprint| {
        fingerprint == (cache.file_size, cache.modified_secs, cache.modified_nanos)
    }) {
        return Ok(false);
    }
    Ok(db.cache_attachment_local_file(
        &snapshot.id,
        snapshot.version,
        &snapshot.file_path,
        cache,
    )?)
}

/// Commit only the hash of the file that was actually verified after transfer.
#[expect(
    clippy::too_many_arguments,
    reason = "the transfer result and local concurrency guard are independent inputs"
)]
pub(super) fn commit_attachment_success(
    db: &Database,
    target: &str,
    object_key: &str,
    remote_version: &str,
    sha256: &str,
    file_path: &str,
    expected: &AttachmentFileGuard,
    uploaded: bool,
) -> Result<()> {
    let path = Path::new(file_path);
    let before = file_fingerprint(path).ok();
    if compute_file_hash(path)? != sha256 {
        anyhow::bail!(SyncError::LocalChanged);
    }
    let cache = match before {
        Some(before) if file_fingerprint(path)? == before => Some(LocalFileCache {
            file_size: before.0,
            modified_secs: before.1,
            modified_nanos: before.2,
            sha256: sha256.to_string(),
        }),
        Some(_) => anyhow::bail!(SyncError::LocalChanged),
        None => None,
    };
    db.apply_attachment_success(
        target,
        object_key,
        remote_version,
        sha256,
        file_path,
        expected,
        cache.as_ref(),
        if uploaded {
            cache.as_ref().map(|entry| entry.file_size)
        } else {
            None
        },
    )?;
    Ok(())
}

/// 指纹匹配时复用哈希；新计算的哈希仅在读取前后指纹一致时可缓存。
fn local_file_hash(
    snapshot: &AttachmentSyncSnapshot,
) -> std::io::Result<(String, Option<LocalFileCache>)> {
    let path = Path::new(&snapshot.file_path);
    let before = match file_fingerprint(path) {
        Ok(fingerprint) => fingerprint,
        // 某些文件系统可能无法提供修改时间；不缓存，但仍按完整哈希检查。
        Err(_) => return compute_file_hash(path).map(|hash| (hash, None)),
    };
    if let Some(cache) = &snapshot.local_file_cache
        && before == (cache.file_size, cache.modified_secs, cache.modified_nanos)
    {
        return Ok((cache.sha256.clone(), None));
    }
    let sha256 = compute_file_hash(path)?;
    if file_fingerprint(path)? != before {
        return Err(std::io::Error::other("计算哈希时附件发生变化"));
    }
    Ok((
        sha256.clone(),
        Some(LocalFileCache {
            file_size: before.0,
            modified_secs: before.1,
            modified_nanos: before.2,
            sha256,
        }),
    ))
}

/// 按本地记录、文件基线和相关元数据冲突规划传输。
fn plan_file_actions(
    snapshots: &[AttachmentSyncSnapshot],
    baselines: &HashMap<String, AttachmentFileBaseline>,
    remote_objects: &HashMap<String, String>,
    blocked: &std::collections::HashSet<String>,
) -> Vec<FileActionPlan> {
    let mut plans = Vec::with_capacity(snapshots.len());

    for snap in snapshots {
        let object_key = match models::file_sync::object_key_from_attachment_id(&snap.id) {
            Ok(k) => k,
            Err(_) => {
                plans.push(FileActionPlan::InvalidMetadata {
                    attachment_id: snap.id.clone(),
                });
                continue;
            }
        };

        let remote_version = remote_objects.get(&object_key);
        let baseline = baselines.get(&snap.id);
        let local_state = if Path::new(&snap.file_path).is_absolute() {
            classify_local_file(&snap.file_path)
        } else {
            LocalFileState::Missing
        };
        if blocked.contains(&snap.id) {
            plans.push(FileActionPlan::MetadataConflict {
                attachment_id: snap.id.clone(),
            });
            continue;
        }

        if snap.literature_deleted.is_none() {
            plans.push(FileActionPlan::InvalidMetadata {
                attachment_id: snap.id.clone(),
            });
            continue;
        }
        if snap.is_deleted || snap.literature_deleted == Some(true) {
            match remote_version {
                Some(version) if !version.is_empty() => plans.push(FileActionPlan::Delete {
                    attachment_id: snap.id.clone(),
                    object_key,
                    expected_remote_version: version.clone(),
                }),
                Some(_) => plans.push(FileActionPlan::InvalidMetadata {
                    attachment_id: snap.id.clone(),
                }),
                None => plans.push(FileActionPlan::ClearBaseline {
                    attachment_id: snap.id.clone(),
                }),
            }
            continue;
        }

        match local_state {
            LocalFileState::Missing => match remote_version {
                Some(_) => {
                    plans.push(FileActionPlan::Download {
                        attachment_id: snap.id.clone(),
                        object_key,
                        target_file_name: snap.file_name.clone(),
                        expected_local_hash: None,
                        local_file_cache: None,
                        adopt_baseline: false,
                    });
                }
                None => {
                    // 双缺失 → UnrecoverableMissing
                    plans.push(FileActionPlan::UnrecoverableMissing {
                        attachment_id: snap.id.clone(),
                    });
                }
            },
            LocalFileState::RegularFile => match remote_version {
                None => {
                    plans.push(FileActionPlan::Upload {
                        attachment_id: snap.id.clone(),
                        object_key,
                        local_path: PathBuf::from(&snap.file_path),
                    });
                }
                Some(remote_ver) => {
                    // 本地存在、远端存在
                    if let Some(b) = baseline {
                        if b.remote_version == *remote_ver {
                            match local_file_hash(snap) {
                                Ok((local_sha256, local_file_cache)) => {
                                    if local_sha256 == b.local_sha256 {
                                        plans.push(FileActionPlan::Skip {
                                            attachment_id: snap.id.clone(),
                                            local_file_cache,
                                        });
                                    } else {
                                        plans.push(FileActionPlan::UpdateObject {
                                            attachment_id: snap.id.clone(),
                                            object_key,
                                            local_path: PathBuf::from(&snap.file_path),
                                            expected_remote_version: remote_ver.clone(),
                                            local_sha256,
                                        });
                                    }
                                }
                                Err(_) => {
                                    plans.push(FileActionPlan::UnknownVersionDivergence {
                                        attachment_id: snap.id.clone(),
                                        object_key,
                                        remote_version: remote_ver.clone(),
                                        local_sha256: String::new(),
                                    });
                                }
                            }
                        } else {
                            // Baseline 版本不同于远端 → 比较本地哈希
                            match local_file_hash(snap) {
                                Ok((local_sha256, local_file_cache)) => {
                                    if local_sha256 == b.local_sha256 {
                                        // 本地未改动，安全下载
                                        plans.push(FileActionPlan::Download {
                                            attachment_id: snap.id.clone(),
                                            object_key,
                                            target_file_name: snap.file_name.clone(),
                                            expected_local_hash: Some(local_sha256),
                                            local_file_cache,
                                            adopt_baseline: false,
                                        });
                                    } else {
                                        // 本地已修改，记录冲突
                                        plans.push(FileActionPlan::FileConflict {
                                            attachment_id: snap.id.clone(),
                                            object_key,
                                            remote_version: remote_ver.clone(),
                                            local_sha256,
                                        });
                                    }
                                }
                                Err(_) => {
                                    // 哈希计算失败，记录未知分歧
                                    plans.push(FileActionPlan::UnknownVersionDivergence {
                                        attachment_id: snap.id.clone(),
                                        object_key,
                                        remote_version: remote_ver.clone(),
                                        local_sha256: String::new(),
                                    });
                                }
                            }
                        }
                    } else {
                        // 首次见库：本地普通文件与远端对象同时存在但无 baseline，
                        // 下载到临时文件做安全比较，绝不直接替换本地正式文件
                        match local_file_hash(snap) {
                            Ok((hash, _)) => plans.push(FileActionPlan::Download {
                                attachment_id: snap.id.clone(),
                                object_key,
                                target_file_name: snap.file_name.clone(),
                                expected_local_hash: Some(hash),
                                local_file_cache: None,
                                adopt_baseline: true,
                            }),
                            Err(_) => plans.push(FileActionPlan::UnknownVersionDivergence {
                                attachment_id: snap.id.clone(),
                                object_key,
                                remote_version: remote_ver.clone(),
                                local_sha256: String::new(),
                            }),
                        }
                    }
                }
            },
            LocalFileState::NotRegularFile | LocalFileState::Unknown => {
                plans.push(FileActionPlan::LocalUnavailable {
                    attachment_id: snap.id.clone(),
                });
            }
        }
    }

    plans
}

fn file_problem(
    snapshot: &AttachmentSyncSnapshot,
    kind: AttachmentFileProblemKind,
    target: &str,
) -> AttachmentFileProblem {
    AttachmentFileProblem {
        target_fingerprint: target.into(),
        kind,
        literature_id: snapshot.literature_id.clone(),
        literature_title: snapshot.literature_title.clone(),
        attachment_id: snapshot.id.clone(),
        file_name: snapshot.file_name.clone(),
        local_path: snapshot.file_path.clone(),
        object_key: models::file_sync::object_key_from_attachment_id(&snapshot.id)
            .unwrap_or_default(),
    }
}

fn attachment_guard(attachment: &Attachment) -> AttachmentFileGuard {
    AttachmentFileGuard {
        attachment_id: attachment.id.clone(),
        version: i64::from(attachment.version),
        file_path: attachment.file_path.clone(),
    }
}

fn download_temp_path(target: &Path) -> Result<PathBuf> {
    let parent = target
        .parent()
        .ok_or_else(|| anyhow!(SyncError::LocalUnavailable))?;
    Ok(parent.join(format!(".tmp.{}", uuid::Uuid::new_v4())))
}

fn unique_download_file_name(attachment_id: &str, file_name: &str) -> String {
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .unwrap_or_default();
    if stem.len() + 1 + attachment_id.len() + extension.len() > 240 {
        format!("{attachment_id}{extension}")
    } else {
        format!("{stem}_{attachment_id}{extension}")
    }
}

/// Validate one portable filename component without changing its display name.
pub fn sanitize_file_name(raw: &str) -> Result<String> {
    // 1. 检查是否为空或纯空白
    if raw.trim().is_empty() {
        return Err(anyhow!("文件名为空，拒绝处理"));
    }

    // 2. 严禁前导或尾随空白（禁止静默改名，若有则必须报错拒绝）
    if raw != raw.trim() {
        return Err(anyhow!("文件名包含前导或尾随空白字符，拒绝处理"));
    }

    // 3. 拒绝点目录
    if raw == "." || raw == ".." {
        return Err(anyhow!("文件名不能为 '.' 或 '..' 点目录"));
    }

    // 4. 拒绝路径分隔符
    if raw.contains('/') || raw.contains('\\') {
        return Err(anyhow!("文件名包含路径分隔符，拒绝路径逃逸"));
    }

    // 5. 拒绝 NUL 及控制字符
    if raw.contains('\0') || raw.chars().any(|c| c.is_control()) {
        return Err(anyhow!("文件名包含 NUL 或非法控制字符"));
    }

    // 6. 拒绝跨平台非法字符 (Windows: < > : " | ? *)
    if raw
        .chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(anyhow!("文件名包含跨平台非法字符 (<, >, :, \", |, ?, *)"));
    }

    // 7. 拒绝尾随点或空格（Windows 会静默截断）
    if raw.ends_with('.') || raw.ends_with(' ') {
        return Err(anyhow!("文件名不能以点或空格结尾"));
    }

    // 8. 拒绝 Windows 保留设备名 (CON, PRN, AUX, NUL, COM1..9, LPT1..9)
    let stem = match raw.find('.') {
        Some(idx) => &raw[..idx],
        None => raw,
    };
    let upper_stem = stem.to_ascii_uppercase();
    const RESERVED_DEVICE_NAMES: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED_DEVICE_NAMES.contains(&upper_stem.as_str()) {
        return Err(anyhow!("文件名使用了系统保留设备名: {stem}"));
    }

    // 9. 确保作为单个 Path 分段解析后与原始文件名严格一致
    let path = Path::new(raw);
    let single_component = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("无法解析为有效的文件名分段"))?;

    if single_component != raw {
        return Err(anyhow!("文件名包含多级路径分段，拒绝处理"));
    }

    Ok(raw.to_string())
}

const HASH_BUFFER_SIZE: usize = 64 * 1024;

/// 计算文件完整内容的 SHA-256 摘要（十六进制字符串）。
///
/// 调用方负责在阻塞任务中运行此函数。
pub(super) fn compute_file_hash(path: &std::path::Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; HASH_BUFFER_SIZE];

    loop {
        let bytes_read = file.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    let result = hasher.finalize();
    Ok(result.iter().map(|b| format!("{:02x}", b)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File, OpenOptions};
    use std::future::Future;
    use std::io::{Seek, SeekFrom, Write};
    use std::pin::Pin;
    use std::sync::Mutex;

    use file::RemoteObjectEntry;

    fn test_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("lumen-{name}-{}.bin", uuid::Uuid::new_v4()))
    }

    fn write_repeated(file: &mut File, byte: u8, len: usize) -> std::io::Result<()> {
        let chunk = [byte; HASH_BUFFER_SIZE];
        let mut remaining = len;
        while remaining > 0 {
            let bytes_to_write = remaining.min(chunk.len());
            file.write_all(&chunk[..bytes_to_write])?;
            remaining -= bytes_to_write;
        }
        Ok(())
    }

    #[test]
    fn hashes_empty_files_with_standard_sha256() {
        let path = test_path("empty-hash");
        File::create(&path).unwrap();

        let hash = compute_file_hash(&path).unwrap();

        fs::remove_file(&path).unwrap();
        assert_eq!(
            hash,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn hashes_bytes_after_the_legacy_ten_megabyte_boundary() {
        const LEGACY_HASH_READ_SIZE: usize = 10 * 1024 * 1024;
        let path = test_path("full-file-hash");
        let mut file = File::create(&path).unwrap();
        write_repeated(&mut file, 0xA5, LEGACY_HASH_READ_SIZE).unwrap();
        file.write_all(b"first suffix").unwrap();
        file.flush().unwrap();

        let first_hash = compute_file_hash(&path).unwrap();

        let mut file = OpenOptions::new().write(true).open(&path).unwrap();
        file.seek(SeekFrom::Start(LEGACY_HASH_READ_SIZE as u64))
            .unwrap();
        file.write_all(b"other suffix").unwrap();
        file.flush().unwrap();

        let second_hash = compute_file_hash(&path).unwrap();

        fs::remove_file(&path).unwrap();
        assert_ne!(first_hash, second_hash);
    }

    #[test]
    fn reports_file_read_errors_to_the_caller() {
        let path = test_path("missing-hash");

        let error = compute_file_hash(&path).unwrap_err();

        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    }

    fn sample_attachment(
        id: &str,
        is_deleted: bool,
        is_dirty: bool,
        file_path: &str,
    ) -> Attachment {
        Attachment {
            id: id.to_string(),
            literature_id: "lit-1".to_string(),
            file_name: "paper.pdf".to_string(),
            file_path: file_path.to_string(),
            file_size: 1024,
            mime_type: Some("application/pdf".to_string()),
            etag: None,
            hash: None,
            is_main: true,
            is_dirty,
            is_deleted,
            version: 1,
            created_at: 100,
            updated_at: 100,
        }
    }

    /// File-planning fixture; database upload state does not gate transfers.
    fn sample_snapshot(id: &str, is_deleted: bool, file_path: &str) -> AttachmentSyncSnapshot {
        AttachmentSyncSnapshot {
            literature_id: "lit-1".into(),
            literature_title: "Paper".into(),
            literature_deleted: Some(false),
            id: id.to_string(),
            version: 1,
            is_deleted,
            file_path: file_path.to_string(),
            file_name: "paper.pdf".to_string(),
            local_file_cache: None,
        }
    }

    fn sample_snapshot_with_versions(
        id: &str,
        is_deleted: bool,
        file_path: &str,
        version: i64,
    ) -> AttachmentSyncSnapshot {
        AttachmentSyncSnapshot {
            literature_id: "lit-1".into(),
            literature_title: "Paper".into(),
            literature_deleted: Some(false),
            id: id.to_string(),
            version,
            is_deleted,
            file_path: file_path.to_string(),
            file_name: "paper.pdf".to_string(),
            local_file_cache: None,
        }
    }

    #[test]
    fn local_file_cache_is_reused_only_while_fingerprint_matches() {
        let path = test_path("fingerprint-cache");
        fs::write(&path, b"first").unwrap();
        let mut snapshot = sample_snapshot("attachment", false, path.to_str().unwrap());
        let (first_hash, cache) = local_file_hash(&snapshot).unwrap();
        snapshot.local_file_cache = cache;
        let (cached_hash, newly_computed) = local_file_hash(&snapshot).unwrap();
        assert_eq!(cached_hash, first_hash);
        assert!(newly_computed.is_none());

        fs::write(&path, b"different length").unwrap();
        let (changed_hash, new_cache) = local_file_hash(&snapshot).unwrap();
        assert_ne!(changed_hash, first_hash);
        assert!(new_cache.is_some());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_001_planner_update_when_local_hash_differs_under_same_baseline_version() {
        let att_uuid = "550e8400-e29b-41d4-a716-446655440201";
        let obj_key = format!("objects/v1/{att_uuid}");
        let tmp_file =
            std::env::temp_dir().join(format!("lumen-file001-{}.pdf", uuid::Uuid::new_v4()));
        std::fs::write(&tmp_file, b"new local pdf bytes").unwrap();
        let path_str = tmp_file.to_string_lossy().to_string();
        let local_sha = compute_file_hash(&tmp_file).unwrap();

        let mut baselines = HashMap::new();
        baselines.insert(
            att_uuid.to_string(),
            AttachmentFileBaseline {
                attachment_id: att_uuid.to_string(),
                target_fingerprint: "flib-1".to_string(),
                object_key: obj_key.clone(),
                remote_version: "v1".to_string(),
                local_sha256: "old-baseline-sha".to_string(),
                local_presence: true,
                last_success_at: 1,
            },
        );
        let mut remote_objects = HashMap::new();
        remote_objects.insert(obj_key.clone(), "v1".to_string());

        let snap = sample_snapshot_with_versions(att_uuid, false, &path_str, 1);
        let plans = plan_file_actions(
            &[snap],
            &baselines,
            &remote_objects,
            &std::collections::HashSet::new(),
        );
        assert_eq!(
            plans,
            vec![FileActionPlan::UpdateObject {
                attachment_id: att_uuid.to_string(),
                object_key: obj_key,
                local_path: tmp_file.clone(),
                expected_remote_version: "v1".to_string(),
                local_sha256: local_sha,
            }]
        );
        let _ = std::fs::remove_file(&tmp_file);
    }

    #[test]
    fn file_003_tombstone_deletes_current_remote_version_without_old_baseline() {
        let att_uuid = "6ba7b810-9dad-11d1-80b4-00c04fd43005";
        let obj_key = format!("objects/v1/{att_uuid}");
        let mut remote_objects = HashMap::new();
        remote_objects.insert(obj_key.clone(), "remote-v2".to_string());
        // baseline 缺失
        let snap = sample_snapshot_with_versions(att_uuid, true, "/tmp/missing.pdf", 4);
        let plans = plan_file_actions(
            &[snap],
            &HashMap::new(),
            &remote_objects,
            &std::collections::HashSet::new(),
        );
        assert_eq!(
            plans,
            vec![FileActionPlan::Delete {
                attachment_id: att_uuid.to_string(),
                object_key: obj_key.clone(),
                expected_remote_version: "remote-v2".to_string(),
            }]
        );

        // A stale baseline does not cancel an explicit deletion.
        let mut baselines = HashMap::new();
        baselines.insert(
            att_uuid.to_string(),
            AttachmentFileBaseline {
                attachment_id: att_uuid.to_string(),
                target_fingerprint: "flib-1".to_string(),
                object_key: obj_key.clone(),
                remote_version: "remote-v1".to_string(),
                local_sha256: "old".to_string(),
                local_presence: true,
                last_success_at: 1,
            },
        );
        let snap2 = sample_snapshot_with_versions(att_uuid, true, "/tmp/missing.pdf", 4);
        let plans = plan_file_actions(
            &[snap2],
            &baselines,
            &remote_objects,
            &std::collections::HashSet::new(),
        );
        assert_eq!(
            plans,
            vec![FileActionPlan::Delete {
                attachment_id: att_uuid.to_string(),
                object_key: obj_key,
                expected_remote_version: "remote-v2".to_string(),
            }]
        );
    }

    #[tokio::test]
    async fn exclusive_move_preserves_existing_target() {
        let temp = test_path("atomic-temp");
        let target = test_path("atomic-target");

        // 写入目标文件（旧内容）
        std::fs::write(&target, b"old content").unwrap();
        // 写入 temp（新内容）
        std::fs::write(&temp, b"new content").unwrap();

        assert!(file::landing::move_without_overwrite(&temp, &target).is_err());

        let content = std::fs::read(&target).unwrap();
        assert_eq!(content, b"old content");
        assert!(temp.exists(), "source must be retained");
        let _ = std::fs::remove_file(&temp);

        let _ = std::fs::remove_file(&target);
    }

    #[tokio::test]
    async fn exclusive_move_supports_same_filesystem_subdirectory() {
        let temp = test_path("atomic-temp-p1");
        let dir2 = std::env::temp_dir().join(format!("lumen-sub-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir2).unwrap();
        let target = dir2.join("target.bin");

        std::fs::write(&temp, b"test").unwrap();

        let res = file::landing::move_without_overwrite(&temp, &target);
        assert!(res.is_ok());
        assert!(!temp.exists());

        let _ = std::fs::remove_file(&temp);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[tokio::test]
    async fn exclusive_move_rejects_missing_source() {
        let temp = test_path("atomic-missing-temp");
        let target = test_path("atomic-target-missing");

        let res = file::landing::move_without_overwrite(&temp, &target);
        assert!(res.is_err(), "源 temp 缺失必须报错");
    }

    #[test]
    fn sanitize_file_name_validations() {
        // 空白与点目录
        assert!(sanitize_file_name("").is_err());
        assert!(sanitize_file_name("   ").is_err());
        assert!(sanitize_file_name(".").is_err());
        assert!(sanitize_file_name("..").is_err());

        // 严禁静默改写：前导/尾随空格必须拒绝
        assert!(sanitize_file_name(" paper.pdf").is_err());
        assert!(sanitize_file_name("paper.pdf ").is_err());
        assert!(sanitize_file_name("  paper.pdf  ").is_err());

        // 路径分隔符与控制字符
        assert!(sanitize_file_name("foo/bar.pdf").is_err());
        assert!(sanitize_file_name("foo\\bar.pdf").is_err());
        assert!(sanitize_file_name("foo\0bar.pdf").is_err());
        assert!(sanitize_file_name("foo\nbar.pdf").is_err());

        // 跨平台非法字符
        assert!(sanitize_file_name("foo:bar.pdf").is_err());
        assert!(sanitize_file_name("foo*bar.pdf").is_err());
        assert!(sanitize_file_name("foo?bar.pdf").is_err());
        assert!(sanitize_file_name("foo\"bar.pdf").is_err());
        assert!(sanitize_file_name("foo<bar.pdf").is_err());
        assert!(sanitize_file_name("foo>bar.pdf").is_err());
        assert!(sanitize_file_name("foo|bar.pdf").is_err());

        // 尾随点
        assert!(sanitize_file_name("paper.").is_err());
        assert!(sanitize_file_name("paper.pdf.").is_err());

        // Windows 系统保留设备名
        assert!(sanitize_file_name("CON").is_err());
        assert!(sanitize_file_name("con.txt").is_err());
        assert!(sanitize_file_name("aux.pdf").is_err());
        assert!(sanitize_file_name("NUL.doc").is_err());
        assert!(sanitize_file_name("com1.png").is_err());
        assert!(sanitize_file_name("lpt1.pdf").is_err());

        // 合法文件名（保持原始字符串完全不变）
        assert_eq!(sanitize_file_name("paper.pdf").unwrap(), "paper.pdf");
        assert_eq!(
            sanitize_file_name("论文 2026 (v1).pdf").unwrap(),
            "论文 2026 (v1).pdf"
        );
        assert_eq!(
            sanitize_file_name("Nature_Medicine_2026_Review.pdf").unwrap(),
            "Nature_Medicine_2026_Review.pdf"
        );
    }

    // ---------- 规划器：文件状态判定矩阵 ----------

    #[test]
    fn planner_adopts_baseline_via_download_when_no_baseline_and_both_sides_exist() {
        let att_uuid = uuid::Uuid::new_v4().to_string();
        let obj_key = format!("objects/v1/{att_uuid}");
        let tmp_file =
            std::env::temp_dir().join(format!("lumen-planner-{}.pdf", uuid::Uuid::new_v4()));
        std::fs::write(&tmp_file, b"local data").unwrap();

        let mut remote_objects = HashMap::new();
        remote_objects.insert(obj_key.clone(), "remote-v1".to_string());

        let att = sample_snapshot(&att_uuid, false, &tmp_file.to_string_lossy());
        let plans = plan_file_actions(
            &[att],
            &HashMap::new(),
            &remote_objects,
            &std::collections::HashSet::new(),
        );

        assert_eq!(
            plans,
            vec![FileActionPlan::Download {
                attachment_id: att_uuid,
                object_key: obj_key,
                target_file_name: "paper.pdf".to_string(),
                expected_local_hash: Some(compute_file_hash(&tmp_file).unwrap()),
                local_file_cache: None,
                adopt_baseline: true,
            }]
        );

        let _ = std::fs::remove_file(&tmp_file);
    }

    #[test]
    fn planner_downloads_when_version_changed_and_local_hash_matches_baseline() {
        let att_uuid = uuid::Uuid::new_v4().to_string();
        let obj_key = format!("objects/v1/{att_uuid}");
        let tmp_file =
            std::env::temp_dir().join(format!("lumen-planner-{}.pdf", uuid::Uuid::new_v4()));
        std::fs::write(&tmp_file, b"unchanged local content").unwrap();
        let local_hash = compute_file_hash(&tmp_file).unwrap();

        let mut baselines = HashMap::new();
        baselines.insert(
            att_uuid.clone(),
            AttachmentFileBaseline {
                attachment_id: att_uuid.clone(),
                target_fingerprint: "flib-1".to_string(),
                object_key: obj_key.clone(),
                remote_version: "v1".to_string(),
                local_sha256: local_hash,
                local_presence: true,
                last_success_at: 100,
            },
        );
        let mut remote_objects = HashMap::new();
        remote_objects.insert(obj_key.clone(), "v2".to_string());

        let att = sample_snapshot(&att_uuid, false, &tmp_file.to_string_lossy());
        let expected_cache = local_file_hash(&att).unwrap().1;
        let plans = plan_file_actions(
            &[att],
            &baselines,
            &remote_objects,
            &std::collections::HashSet::new(),
        );

        assert_eq!(
            plans,
            vec![FileActionPlan::Download {
                attachment_id: att_uuid,
                object_key: obj_key,
                target_file_name: "paper.pdf".to_string(),
                expected_local_hash: Some(compute_file_hash(&tmp_file).unwrap()),
                local_file_cache: expected_cache,
                adopt_baseline: false,
            }]
        );

        let _ = std::fs::remove_file(&tmp_file);
    }

    #[test]
    fn planner_reports_non_regular_local_file_on_version_change() {
        // 本地路径是目录（非普通文件）且 baseline 版本落后 → 未知分歧，不得 Download/Upload
        let att_uuid = uuid::Uuid::new_v4().to_string();
        let obj_key = format!("objects/v1/{att_uuid}");
        let dir = std::env::temp_dir().join(format!("lumen-planner-dir-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut baselines = HashMap::new();
        baselines.insert(
            att_uuid.clone(),
            AttachmentFileBaseline {
                attachment_id: att_uuid.clone(),
                target_fingerprint: "flib-1".to_string(),
                object_key: obj_key.clone(),
                remote_version: "v1".to_string(),
                local_sha256: "hash".to_string(),
                local_presence: true,
                last_success_at: 100,
            },
        );
        let mut remote_objects = HashMap::new();
        remote_objects.insert(obj_key, "v2".to_string());

        let att = sample_snapshot(&att_uuid, false, &dir.to_string_lossy());
        let plans = plan_file_actions(
            &[att],
            &baselines,
            &remote_objects,
            &std::collections::HashSet::new(),
        );

        assert!(matches!(&plans[0], FileActionPlan::LocalUnavailable { .. }));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn planner_never_uploads_when_local_path_is_not_a_regular_file() {
        // 本地目录 + 远端不存在 + 策略允许 → 仍不得 Upload（本地状态不确定）
        let att_uuid = uuid::Uuid::new_v4().to_string();
        let dir = std::env::temp_dir().join(format!("lumen-planner-dir-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let att = sample_snapshot(&att_uuid, false, &dir.to_string_lossy());
        let plans = plan_file_actions(
            &[att],
            &HashMap::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );

        assert!(matches!(&plans[0], FileActionPlan::LocalUnavailable { .. }));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn planner_restores_adopts_and_uses_file_baselines() {
        let att_uuid = uuid::Uuid::new_v4().to_string();
        let obj_key = format!("objects/v1/{att_uuid}");
        let tmp_file =
            std::env::temp_dir().join(format!("lumen-planner-{}.pdf", uuid::Uuid::new_v4()));
        std::fs::write(&tmp_file, b"data").unwrap();
        let path_str = tmp_file.to_string_lossy().to_string();

        let mut remote_objects = HashMap::new();
        remote_objects.insert(obj_key.clone(), "v1".to_string());

        // a) 本地缺失、远端存在：恢复。
        let att_missing = sample_snapshot(&att_uuid, false, "/non/existent/path.pdf");
        let plans = plan_file_actions(
            &[att_missing],
            &HashMap::new(),
            &remote_objects,
            &std::collections::HashSet::new(),
        );
        assert_eq!(
            plans,
            vec![FileActionPlan::Download {
                attachment_id: att_uuid.clone(),
                object_key: obj_key.clone(),
                target_file_name: "paper.pdf".to_string(),
                expected_local_hash: None,
                local_file_cache: None,
                adopt_baseline: false,
            }]
        );

        // b) 两端存在但无基线：先安全比较。
        let att_present = sample_snapshot(&att_uuid, false, &path_str);
        let plans = plan_file_actions(
            &[att_present],
            &HashMap::new(),
            &remote_objects,
            &std::collections::HashSet::new(),
        );
        assert_eq!(
            plans,
            vec![FileActionPlan::Download {
                attachment_id: att_uuid.clone(),
                object_key: obj_key.clone(),
                target_file_name: "paper.pdf".to_string(),
                expected_local_hash: Some(compute_file_hash(&tmp_file).unwrap()),
                local_file_cache: None,
                adopt_baseline: true,
            }]
        );

        // c) 明确删除记录与文件基线匹配：条件删除。
        let mut baselines = HashMap::new();
        baselines.insert(
            att_uuid.clone(),
            AttachmentFileBaseline {
                attachment_id: att_uuid.clone(),
                target_fingerprint: "flib-1".to_string(),
                object_key: obj_key.clone(),
                remote_version: "v1".to_string(),
                local_sha256: "h".to_string(),
                local_presence: true,
                last_success_at: 1,
            },
        );
        let att_tomb = sample_snapshot(&att_uuid, true, &path_str);
        let plans = plan_file_actions(
            &[att_tomb],
            &baselines,
            &remote_objects,
            &std::collections::HashSet::new(),
        );
        assert_eq!(
            plans,
            vec![FileActionPlan::Delete {
                attachment_id: att_uuid.clone(),
                object_key: obj_key.clone(),
                expected_remote_version: "v1".into(),
            }]
        );

        // d) 本地存在、远端缺失：条件新建。
        let att_active = sample_snapshot(&att_uuid, false, &path_str);
        let plans = plan_file_actions(
            &[att_active],
            &HashMap::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );
        assert_eq!(
            plans,
            vec![FileActionPlan::Upload {
                attachment_id: att_uuid.clone(),
                object_key: obj_key.clone(),
                local_path: tmp_file.clone(),
            }]
        );

        let _ = std::fs::remove_file(&tmp_file);
    }

    // ---------- 首次见库安全比较：可控测试后端（仅存在于测试模块） ----------

    const TEST_TARGET_FINGERPRINT: &str = "test-fingerprint";

    struct TestRemoteObject {
        content: Vec<u8>,
        version: String,
    }

    struct TestBackend {
        name: &'static str,
        objects: Arc<Mutex<HashMap<String, TestRemoteObject>>>,
        fail_overwrite: bool,
        download_calls: Arc<std::sync::atomic::AtomicUsize>,
        delete_calls: Arc<std::sync::atomic::AtomicUsize>,
        fail_download: AtomicBool,
        empty_remote_version: AtomicBool,
        temp_as_directory: AtomicBool,
        update_unsupported: AtomicBool,
        update_force_conflict: AtomicBool,
        corrupt_local_path: Mutex<Option<PathBuf>>,
        /// 下载期间把该目录设为只读，模拟后续数据库写入失败
        readonly_dir: Mutex<Option<PathBuf>>,
        concurrent_write: Mutex<Option<(PathBuf, Vec<u8>)>>,
        upload_write: Mutex<Option<Vec<u8>>>,
        /// FILE-002 测试：download 返回版本覆盖（模拟 list 后版本变化）
        download_version_override: Mutex<Option<String>>,
    }

    impl TestBackend {
        fn new() -> Self {
            Self {
                name: "test",
                objects: Arc::new(Mutex::new(HashMap::new())),
                fail_overwrite: false,
                download_calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                delete_calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                fail_download: AtomicBool::new(false),
                empty_remote_version: AtomicBool::new(false),
                temp_as_directory: AtomicBool::new(false),
                update_unsupported: AtomicBool::new(false),
                update_force_conflict: AtomicBool::new(false),
                corrupt_local_path: Mutex::new(None),
                readonly_dir: Mutex::new(None),
                concurrent_write: Mutex::new(None),
                upload_write: Mutex::new(None),
                download_version_override: Mutex::new(None),
            }
        }

        fn put_object(&self, object_key: &str, content: &[u8], version: &str) {
            self.objects.lock().unwrap().insert(
                object_key.to_string(),
                TestRemoteObject {
                    content: content.to_vec(),
                    version: version.to_string(),
                },
            );
        }
    }

    impl AttachmentBackend for TestBackend {
        fn name(&self) -> &str {
            self.name
        }

        fn is_enabled(&self) -> bool {
            true
        }

        fn test_connection(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            Box::pin(async { Ok(()) })
        }

        fn prepare_target(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            Box::pin(async { Ok(()) })
        }

        fn list_objects(
            &self,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<RemoteObjectEntry>>> + Send>> {
            // trait 返回的 future 是 'static：在 future 外快照后端状态
            let entries: Vec<RemoteObjectEntry> = self
                .objects
                .lock()
                .unwrap()
                .iter()
                .map(|(key, obj)| RemoteObjectEntry {
                    object_key: key.clone(),
                    remote_version: obj.version.clone(),
                })
                .collect();
            Box::pin(async move { Ok(entries) })
        }

        fn upload_object_if_absent(
            &self,
            object_key: String,
            local_path: PathBuf,
        ) -> Pin<Box<dyn Future<Output = Result<UploadObjectResult>> + Send>> {
            // trait 返回的 future 是 'static：同步完成后返回就绪 future
            let mut objects = self.objects.lock().unwrap();
            let result = match objects.entry(object_key) {
                std::collections::hash_map::Entry::Occupied(_) => {
                    Ok(UploadObjectResult::AlreadyExists)
                }
                std::collections::hash_map::Entry::Vacant(slot) => match std::fs::read(&local_path)
                {
                    Ok(content) => {
                        slot.insert(TestRemoteObject {
                            content,
                            version: "uploaded-v1".to_string(),
                        });
                        if let Some(bytes) = self.upload_write.lock().unwrap().take() {
                            std::fs::write(&local_path, bytes).unwrap();
                        }
                        Ok(UploadObjectResult::Created("uploaded-v1".to_string()))
                    }
                    Err(e) => Err(e.into()),
                },
            };
            Box::pin(async move { result })
        }

        fn overwrite_object(
            &self,
            object_key: String,
            local_path: PathBuf,
        ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
            if self.fail_overwrite {
                return Box::pin(async { anyhow::bail!("injected overwrite failure") });
            }
            let result = std::fs::read(local_path)
                .map(|content| {
                    self.put_object(&object_key, &content, "overwritten-v1");
                    "overwritten-v1".to_string()
                })
                .map_err(Into::into);
            Box::pin(async move { result })
        }

        fn update_object_if_version(
            &self,
            object_key: String,
            local_path: PathBuf,
            expected_remote_version: String,
        ) -> Pin<Box<dyn Future<Output = Result<UpdateObjectResult>> + Send>> {
            if self.update_unsupported.load(Ordering::Relaxed) {
                return Box::pin(async move { Ok(UpdateObjectResult::Unsupported) });
            }
            if self.update_force_conflict.load(Ordering::Relaxed) {
                return Box::pin(async move { Ok(UpdateObjectResult::VersionConflict) });
            }
            let mut objects = self.objects.lock().unwrap();
            let result = match objects.get_mut(&object_key) {
                None => Ok(UpdateObjectResult::VersionConflict),
                Some(obj) if obj.version != expected_remote_version => {
                    Ok(UpdateObjectResult::VersionConflict)
                }
                Some(obj) => match std::fs::read(&local_path) {
                    Ok(content) => {
                        obj.content = content;
                        let new_version = format!("{expected_remote_version}+upd");
                        obj.version = new_version.clone();
                        Ok(UpdateObjectResult::Updated(new_version))
                    }
                    Err(e) => Err(e.into()),
                },
            };
            Box::pin(async move { result })
        }

        fn download_object(
            &self,
            object_key: String,
            temporary_path: PathBuf,
        ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send>> {
            self.download_calls.fetch_add(1, Ordering::Relaxed);
            // trait 返回的 future 是 'static：在 future 外快照后端状态
            let fail_download = self.fail_download.load(Ordering::Relaxed);
            let empty_remote_version = self.empty_remote_version.load(Ordering::Relaxed);
            let temp_as_directory = self.temp_as_directory.load(Ordering::Relaxed);
            let corrupt_local_path = self.corrupt_local_path.lock().unwrap().clone();
            let readonly_dir = self.readonly_dir.lock().unwrap().clone();
            let concurrent_write = self.concurrent_write.lock().unwrap().clone();
            let version_override = self.download_version_override.lock().unwrap().clone();
            let object = self
                .objects
                .lock()
                .unwrap()
                .get(&object_key)
                .map(|obj| (obj.content.clone(), obj.version.clone()));

            Box::pin(async move {
                if fail_download {
                    // 模拟传输失败：先写入部分内容再报错，验证调用方清理临时文件
                    let _ = std::fs::write(&temporary_path, b"partial");
                    anyhow::bail!("injected download failure");
                }
                // 可选副作用：下载期间把本地正式文件替换为空目录，
                // 模拟比较期间本地文件状态变化
                if let Some(path) = corrupt_local_path {
                    let _ = std::fs::remove_file(&path);
                    let _ = std::fs::create_dir_all(&path);
                }
                // 可选副作用：下载完成后（返回前）把数据库所在目录设为只读，
                // 使本轮后续数据库写入（baseline）失败
                if let Some(dir) = readonly_dir {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ =
                            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555));
                    }
                    #[cfg(windows)]
                    {
                        if let Ok(meta) = std::fs::metadata(&dir) {
                            let mut perms = meta.permissions();
                            perms.set_readonly(true);
                            let _ = std::fs::set_permissions(&dir, perms);
                        }
                    }
                }
                let Some((content, version)) = object else {
                    return Ok(None);
                };
                if temp_as_directory {
                    // 模拟临时文件异常：temp 位置是目录而非普通文件，导致 temp 哈希失败
                    std::fs::create_dir_all(&temporary_path)?;
                    return Ok(Some(version));
                }
                std::fs::write(&temporary_path, &content)?;
                if let Some((path, bytes)) = concurrent_write {
                    let _ = std::fs::write(&path, bytes);
                }
                if empty_remote_version {
                    return Ok(Some(String::new()));
                }
                if let Some(v) = version_override {
                    return Ok(Some(v));
                }
                Ok(Some(version))
            })
        }

        fn delete_object(
            &self,
            object_key: String,
            expected_remote_version: String,
        ) -> Pin<Box<dyn Future<Output = Result<DeleteObjectResult>> + Send>> {
            self.delete_calls.fetch_add(1, Ordering::Relaxed);
            let mut objects = self.objects.lock().unwrap();
            let result = match objects.get(&object_key) {
                None => Ok(DeleteObjectResult::AlreadyAbsent),
                Some(obj) if obj.version != expected_remote_version => {
                    Ok(DeleteObjectResult::VersionConflict)
                }
                Some(_) => {
                    objects.remove(&object_key);
                    Ok(DeleteObjectResult::Deleted)
                }
            };
            Box::pin(async move { result })
        }

        fn configuration_fingerprint(
            &self,
        ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
            Box::pin(async { Ok("test-fingerprint".to_string()) })
        }
    }

    fn temp_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-fsync-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn create_test_service(dir: &Path, backend: TestBackend) -> FileSyncService {
        // 默认使用内存数据库；需要模拟数据库写入失败的测试传入文件路径
        let db = Arc::new(Database::new(":memory:").unwrap());
        db.insert_literature(&models::Literature {
            id: "lit-1".into(),
            title: "Paper".into(),
            authors: Vec::new(),
            year: None,
            month: None,
            day: None,
            literature_type: models::LiteratureType::Article,
            bibtex_data: None,
            publication: None,
            volume: None,
            issue: None,
            pages: None,
            abstract_text: None,
            doi: None,
            arxiv_id: None,
            url: None,
            tags: Vec::new(),
            rating: 0,
            folder_ids: Vec::new(),
            attachments: Vec::new(),
            reading_status: models::ReadingStatus::Unread,
            is_dirty: false,
            is_deleted: false,
            version: 1,
            created_at: 0,
            updated_at: 0,
        })
        .unwrap();
        db.set_sync_meta("database_sync_target", "test").unwrap();
        db.confirm_file_target("test-fingerprint").unwrap();
        db.set_sync_meta("active_file_target", "test-fingerprint")
            .unwrap();
        let file_manager = LocalFileManager::new(dir).unwrap();
        let notify_ui: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let notify_download_started: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        FileSyncService::new(
            db,
            file_manager,
            Box::new(backend),
            notify_ui,
            notify_download_started,
        )
    }

    #[tokio::test]
    async fn swap_backend_is_safe_in_async_context() {
        let dir = temp_test_dir("swap-backend");
        let service = create_test_service(&dir, TestBackend::new());

        service
            .swap_backend(Box::new(file::noop::NoopBackend))
            .await;

        let backend = service.backend().await;
        assert_eq!(backend.name(), "noop");
    }

    #[tokio::test]
    async fn first_upload_does_not_confirm_baseline_if_file_changes_during_transfer() {
        let dir = temp_test_dir("upload-concurrent-edit");
        let path = dir.join("paper.pdf");
        std::fs::write(&path, b"original").unwrap();
        let backend = TestBackend::new();
        *backend.upload_write.lock().unwrap() = Some(b"changed while uploading".to_vec());
        let service = create_test_service(&dir, backend);
        let id = uuid::Uuid::new_v4().to_string();
        service
            .db
            .insert_attachment(&sample_attachment(
                &id,
                false,
                false,
                path.to_str().unwrap(),
            ))
            .unwrap();
        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.waiting, 1);
        assert_eq!(summary.uploaded, 0);
        assert!(
            service
                .db
                .get_attachment_file_baseline(&id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"changed while uploading");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn on_demand_download_keeps_verified_local_cache() {
        let dir = temp_test_dir("pending-download-cache");
        let path = dir.join("paper.pdf");
        std::fs::write(&path, b"local unchanged").unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let key = format!("objects/v1/{id}");
        let backend = TestBackend::new();
        backend.put_object(&key, b"remote newer", "remote-v2");
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &id,
                false,
                false,
                path.to_str().unwrap(),
            ))
            .unwrap();
        let hash = compute_file_hash(&path).unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.into(),
                object_key: key,
                remote_version: "remote-v1".into(),
                local_sha256: hash.clone(),
                local_presence: true,
                last_success_at: 1,
            })
            .unwrap();
        service.set_on_demand(true);
        assert_eq!(
            service
                .sync_file_round("test-round")
                .await
                .unwrap()
                .pending_download,
            1
        );
        let snapshot = service.db.attachment_sync_snapshot(&id).unwrap().unwrap();
        assert_eq!(snapshot.local_file_cache.as_ref().unwrap().sha256, hash);
        assert!(local_file_hash(&snapshot).unwrap().1.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn create_file_backed_test_service(
        dir: &Path,
        db_path: &Path,
        backend: TestBackend,
    ) -> FileSyncService {
        let db = Arc::new(Database::new(db_path).unwrap());
        db.insert_literature(&models::Literature {
            id: "lit-1".into(),
            title: "Paper".into(),
            authors: Vec::new(),
            year: None,
            month: None,
            day: None,
            literature_type: models::LiteratureType::Article,
            bibtex_data: None,
            publication: None,
            volume: None,
            issue: None,
            pages: None,
            abstract_text: None,
            doi: None,
            arxiv_id: None,
            url: None,
            tags: Vec::new(),
            rating: 0,
            folder_ids: Vec::new(),
            attachments: Vec::new(),
            reading_status: models::ReadingStatus::Unread,
            is_dirty: false,
            is_deleted: false,
            version: 1,
            created_at: 0,
            updated_at: 0,
        })
        .unwrap();
        db.set_sync_meta("database_sync_target", "test").unwrap();
        db.confirm_file_target("test-fingerprint").unwrap();
        db.set_sync_meta("active_file_target", "test-fingerprint")
            .unwrap();
        let file_manager = LocalFileManager::new(dir).unwrap();
        let notify_ui: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let notify_download_started: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        FileSyncService::new(
            db,
            file_manager,
            Box::new(backend),
            notify_ui,
            notify_download_started,
        )
    }

    #[tokio::test]
    async fn isolated_two_clients_download_on_demand_conflict_and_propagate_tombstone() {
        let root = temp_test_dir("two-clients-acceptance");
        let a_dir = root.join("a");
        let b_dir = root.join("b");
        std::fs::create_dir_all(&a_dir).unwrap();
        std::fs::create_dir_all(&b_dir).unwrap();
        let a_backend = TestBackend::new();
        let objects = a_backend.objects.clone();
        let mut b_backend = TestBackend::new();
        b_backend.objects = objects.clone();
        let a = create_file_backed_test_service(&a_dir, &a_dir.join("client.db"), a_backend);
        let b = create_file_backed_test_service(&b_dir, &b_dir.join("client.db"), b_backend);
        let id = uuid::Uuid::new_v4().to_string();
        let key = format!("objects/v1/{id}");
        let a_path = a_dir.join("source.pdf");
        let original = format!("%PDF-1.7\n{}\n%%EOF", uuid::Uuid::new_v4()).into_bytes();
        std::fs::write(&a_path, &original).unwrap();
        a.db.insert_attachment(&sample_attachment(
            &id,
            false,
            false,
            &a_path.to_string_lossy(),
        ))
        .unwrap();
        b.db.insert_attachment(&sample_attachment(&id, false, false, ""))
            .unwrap();
        assert_eq!(a.sync_file_round("test-round").await.unwrap().uploaded, 1);
        assert_eq!(
            a.db.get_attachment(&id).unwrap().unwrap().file_size,
            original.len() as u64
        );
        assert_eq!(
            a.db.attachment_sync_snapshot(&id)
                .unwrap()
                .unwrap()
                .local_file_cache
                .unwrap()
                .sha256,
            compute_file_hash(&a_path).unwrap()
        );
        b.set_on_demand(true);
        assert_eq!(
            b.sync_file_round("test-round")
                .await
                .unwrap()
                .pending_download,
            1
        );
        b.prepare_attachment_for_open(&id).await.unwrap();
        let b_path = PathBuf::from(b.db.get_attachment(&id).unwrap().unwrap().file_path);
        assert!(b_path.starts_with(&b_dir));
        assert_eq!(std::fs::read(&b_path).unwrap(), original);
        assert_eq!(
            b.db.attachment_sync_snapshot(&id)
                .unwrap()
                .unwrap()
                .local_file_cache
                .unwrap()
                .sha256,
            compute_file_hash(&b_path).unwrap()
        );
        std::fs::write(&a_path, b"new client a bytes").unwrap();
        assert_eq!(a.sync_file_round("test-round").await.unwrap().uploaded, 1);
        assert_eq!(
            a.db.get_attachment(&id).unwrap().unwrap().file_size,
            b"new client a bytes".len() as u64
        );
        std::fs::write(&b_path, b"independent client b edit").unwrap();
        assert_eq!(b.sync_file_round("test-round").await.unwrap().conflicts, 1);
        assert_eq!(
            std::fs::read(&b_path).unwrap(),
            b"independent client b edit"
        );
        assert_eq!(objects.lock().unwrap()[&key].content, b"new client a bytes");
        // Deletion is explicit metadata intent, not inferred from file absence.
        a.db.delete_attachment(&id).unwrap();
        assert_eq!(a.sync_file_round("test-round").await.unwrap().deleted, 1);
        assert!(!objects.lock().unwrap().contains_key(&key));
        // A normal record still missing one side supplements it instead of deleting local bytes.
        let result = b.sync_file_round("test-round").await.unwrap();
        assert_eq!(result.uploaded, 1);
        assert_eq!(
            objects.lock().unwrap()[&key].content,
            b"independent client b edit"
        );
        drop(a);
        drop(b);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn cached_attachment_edit_while_closed_is_detected_after_reopen() {
        let dir = temp_test_dir("offline-file-edit");
        let db_path = dir.join("client.db");
        let path = dir.join("paper.pdf");
        let id = uuid::Uuid::new_v4().to_string();
        std::fs::write(&path, b"original bytes").unwrap();
        {
            let service = create_file_backed_test_service(&dir, &db_path, TestBackend::new());
            service
                .db
                .insert_attachment(&sample_attachment(
                    &id,
                    false,
                    false,
                    path.to_str().unwrap(),
                ))
                .unwrap();
            assert_eq!(
                service
                    .sync_file_round("test-round")
                    .await
                    .unwrap()
                    .uploaded,
                1
            );
        }
        std::fs::write(&path, b"edited while closed, with different size").unwrap();
        let db = Database::new(&db_path).unwrap();
        let snapshot = db.attachment_sync_snapshot(&id).unwrap().unwrap();
        let old_hash = snapshot.local_file_cache.as_ref().unwrap().sha256.clone();
        let (new_hash, cache) = local_file_hash(&snapshot).unwrap();
        assert_ne!(old_hash, new_hash);
        assert!(cache.is_some());
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn webdav_setup_use_local_overwrites_matching_objects_and_keeps_remote_extras() {
        let dir = temp_test_dir("webdav-use-local");
        let local_id = uuid::Uuid::new_v4().to_string();
        let deleted_id = uuid::Uuid::new_v4().to_string();
        let missing_id = uuid::Uuid::new_v4().to_string();
        let extra_id = uuid::Uuid::new_v4().to_string();
        let key = format!("objects/v1/{local_id}");
        let deleted_key = format!("objects/v1/{deleted_id}");
        let missing_key = format!("objects/v1/{missing_id}");
        let extra_key = format!("objects/v1/{extra_id}");
        let local_path = dir.join("paper.pdf");
        let deleted_path = dir.join("deleted.pdf");
        std::fs::write(&local_path, b"local authoritative").unwrap();
        std::fs::write(&deleted_path, b"deleted local bytes").unwrap();
        let mut backend = TestBackend::new();
        backend.name = "webdav";
        backend.put_object(&key, b"old remote bytes", "remote-old");
        backend.put_object(&deleted_key, b"keep deleted remote", "deleted-v1");
        backend.put_object(&missing_key, b"keep missing remote", "missing-v1");
        backend.put_object(&extra_key, b"keep extra", "extra-v1");
        let objects = backend.objects.clone();
        let downloads = backend.download_calls.clone();
        let deletes = backend.delete_calls.clone();
        let service = create_test_service(&dir, backend);
        for attachment in [
            sample_attachment(&local_id, false, true, &local_path.to_string_lossy()),
            sample_attachment(&deleted_id, true, false, &deleted_path.to_string_lossy()),
            sample_attachment(
                &missing_id,
                false,
                false,
                &dir.join("missing.pdf").to_string_lossy(),
            ),
        ] {
            service.db.insert_attachment(&attachment).unwrap();
        }
        service.db.set_webdav_setup_pending(true).unwrap();
        service
            .confirm_webdav_setup(WebDavSetupDirection::UseLocal)
            .await
            .unwrap();
        let remote = objects.lock().unwrap();
        assert_eq!(remote[&key].content, b"local authoritative");
        assert_eq!(remote[&deleted_key].content, b"keep deleted remote");
        assert_eq!(remote[&missing_key].content, b"keep missing remote");
        assert_eq!(remote[&extra_key].content, b"keep extra");
        assert_eq!(remote.len(), 4);
        assert_eq!(downloads.load(Ordering::Relaxed), 0);
        assert_eq!(deletes.load(Ordering::Relaxed), 0);
        assert_eq!(std::fs::read(&local_path).unwrap(), b"local authoritative");
        assert!(!service.db.webdav_setup_pending().unwrap());
        let baseline = service
            .db
            .get_attachment_file_baseline(&local_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "overwritten-v1");
        assert_eq!(
            baseline.local_sha256,
            compute_file_hash(&local_path).unwrap()
        );
        assert!(
            service
                .db
                .get_attachment(&local_id)
                .unwrap()
                .unwrap()
                .is_dirty
        );
        drop(remote);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn webdav_setup_use_remote_defers_download_to_normal_round() {
        // 空的临时附件目录不触发系统回收站操作，仅验证切换与下载的职责边界。
        for on_demand in [true, false] {
            let dir = temp_test_dir("webdav-use-remote");
            let id = uuid::Uuid::new_v4().to_string();
            let path = dir.join("paper.pdf");
            let key = format!("objects/v1/{id}");
            let mut backend = TestBackend::new();
            backend.name = "webdav";
            backend.put_object(&key, b"remote authoritative", "remote-v1");
            let downloads = backend.download_calls.clone();
            let deletes = backend.delete_calls.clone();
            let service = create_test_service(&dir, backend);
            service.set_on_demand(on_demand);
            service
                .db
                .insert_attachment(&sample_attachment(
                    &id,
                    false,
                    false,
                    &path.to_string_lossy(),
                ))
                .unwrap();
            service.db.set_webdav_setup_pending(true).unwrap();
            service
                .confirm_webdav_setup(WebDavSetupDirection::UseRemote)
                .await
                .unwrap();
            assert!(!path.exists());
            assert_eq!(downloads.load(Ordering::Relaxed), 0);
            assert_eq!(deletes.load(Ordering::Relaxed), 0);
            assert!(!service.db.webdav_setup_pending().unwrap());
            assert!(!service.db.get_attachment(&id).unwrap().unwrap().is_deleted);

            let summary = service.sync_file_round("test-round").await.unwrap();
            assert_eq!(summary.failed, 0);
            if on_demand {
                assert_eq!(summary.pending_download, 1);
                assert_eq!(downloads.load(Ordering::Relaxed), 0);
                assert!(!path.exists());
                assert!(
                    service
                        .db
                        .get_pending_download(&id, TEST_TARGET_FINGERPRINT)
                        .unwrap()
                        .is_some()
                );
            } else {
                assert_eq!(summary.downloaded, 1);
                assert_eq!(downloads.load(Ordering::Relaxed), 1);
                let restored = service.db.get_attachment(&id).unwrap().unwrap().file_path;
                assert_eq!(std::fs::read(restored).unwrap(), b"remote authoritative");
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[tokio::test]
    async fn webdav_setup_upload_failure_blocks_normal_round_until_reconfirmed() {
        let dir = temp_test_dir("webdav-upload-failure");
        let id = uuid::Uuid::new_v4().to_string();
        let path = dir.join("paper.pdf");
        std::fs::write(&path, b"keep local").unwrap();
        let mut backend = TestBackend::new();
        backend.name = "webdav";
        backend.fail_overwrite = true;
        let downloads = backend.download_calls.clone();
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &id,
                false,
                false,
                &path.to_string_lossy(),
            ))
            .unwrap();
        service.db.set_webdav_setup_pending(true).unwrap();
        assert!(
            service
                .confirm_webdav_setup(WebDavSetupDirection::UseLocal)
                .await
                .is_err()
        );
        assert!(service.db.webdav_setup_pending().unwrap());
        let summary = service.sync_file_round("test-round").await.unwrap();
        assert!(matches!(
            summary.preflight,
            FilePreflight::InitializationRequired
        ));
        assert_eq!(summary.uploaded + summary.downloaded, 0);
        assert_eq!(downloads.load(Ordering::Relaxed), 0);
        assert_eq!(std::fs::read(&path).unwrap(), b"keep local");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn webdav_setup_trash_failure_keeps_pending_and_never_downloads() {
        let dir = temp_test_dir("webdav-trash-failure");
        let mut backend = TestBackend::new();
        backend.name = "webdav";
        let downloads = backend.download_calls.clone();
        let service = create_test_service(&dir, backend);
        service.db.set_webdav_setup_pending(true).unwrap();
        // 将临时附件目录变成普通文件，read_dir 立即失败，不调用系统回收站。
        std::fs::remove_dir(&dir).unwrap();
        std::fs::write(&dir, b"unavailable directory").unwrap();
        assert!(
            service
                .confirm_webdav_setup(WebDavSetupDirection::UseRemote)
                .await
                .is_err()
        );
        assert!(service.db.webdav_setup_pending().unwrap());
        assert_eq!(downloads.load(Ordering::Relaxed), 0);
        assert_eq!(std::fs::read(&dir).unwrap(), b"unavailable directory");
        std::fs::remove_file(dir).unwrap();
    }

    fn no_temp_leftovers(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .all(|entry| !entry.file_name().to_string_lossy().starts_with(".tmp."))
    }

    fn insert_file_conflict(
        service: &FileSyncService,
        attachment_id: &str,
        object_key: &str,
        path: &Path,
        remote_version: &str,
        reason: &str,
    ) {
        service
            .db
            .upsert_file_conflict(&AttachmentFileConflict {
                attachment_id: attachment_id.to_string(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.to_string(),
                remote_version: remote_version.to_string(),
                local_sha256: compute_file_hash(path).unwrap(),
                reason: reason.to_string(),
                created_at: 0,
            })
            .unwrap();
    }

    fn assert_conflict_remains(service: &FileSyncService, attachment_id: &str, reason: &str) {
        assert!(
            service
                .db
                .get_attachment_file_conflicts(attachment_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .iter()
                .any(|conflict| conflict.reason == reason)
        );
    }

    #[tokio::test]
    async fn resolve_conflict_keep_local_updates_remote_and_commits_baseline() {
        let dir = temp_test_dir("resolve-keep-local");
        let attachment_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{attachment_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local choice").unwrap();
        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote choice", "remote-v1");
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &attachment_id,
                false,
                false,
                &formal.to_string_lossy(),
            ))
            .unwrap();
        insert_file_conflict(
            &service,
            &attachment_id,
            &object_key,
            &formal,
            "remote-v1",
            "file_conflict",
        );

        service
            .resolve_conflict_keep_local(&attachment_id, TEST_TARGET_FINGERPRINT, "file_conflict")
            .await
            .unwrap();

        let baseline = service
            .db
            .get_attachment_file_baseline(&attachment_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "remote-v1+upd");
        assert_eq!(baseline.local_sha256, compute_file_hash(&formal).unwrap());
        assert!(
            service
                .db
                .get_attachment_file_conflicts(&attachment_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_empty()
        );
        assert_eq!(std::fs::read(&formal).unwrap(), b"local choice");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn resolve_conflict_keep_local_unsupported_keeps_conflict() {
        let dir = temp_test_dir("resolve-keep-local-unsupported");
        let attachment_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{attachment_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local choice").unwrap();
        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote choice", "remote-v1");
        backend.update_unsupported.store(true, Ordering::Relaxed);
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &attachment_id,
                false,
                false,
                &formal.to_string_lossy(),
            ))
            .unwrap();
        insert_file_conflict(
            &service,
            &attachment_id,
            &object_key,
            &formal,
            "remote-v1",
            "file_conflict",
        );

        assert!(
            service
                .resolve_conflict_keep_local(
                    &attachment_id,
                    TEST_TARGET_FINGERPRINT,
                    "file_conflict"
                )
                .await
                .is_err()
        );
        assert_conflict_remains(&service, &attachment_id, "file_conflict");
        assert!(
            service
                .db
                .get_attachment_file_baseline(&attachment_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn resolve_conflict_take_remote_replaces_file_and_commits_baseline() {
        let dir = temp_test_dir("resolve-take-remote");
        let attachment_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{attachment_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local choice").unwrap();
        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote choice", "remote-v1");
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &attachment_id,
                false,
                false,
                &formal.to_string_lossy(),
            ))
            .unwrap();
        insert_file_conflict(
            &service,
            &attachment_id,
            &object_key,
            &formal,
            "remote-v1",
            "file_conflict",
        );

        service
            .resolve_conflict_take_remote(&attachment_id, TEST_TARGET_FINGERPRINT, "file_conflict")
            .await
            .unwrap();

        assert_eq!(std::fs::read(&formal).unwrap(), b"remote choice");
        let baseline = service
            .db
            .get_attachment_file_baseline(&attachment_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "remote-v1");
        assert!(
            service
                .db
                .get_attachment_file_conflicts(&attachment_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_empty()
        );
        assert!(no_temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn resolve_conflict_take_remote_download_failure_keeps_conflict_and_cleans_temp() {
        let dir = temp_test_dir("resolve-take-remote-download-failure");
        let attachment_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{attachment_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local choice").unwrap();
        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote choice", "remote-v1");
        backend.fail_download.store(true, Ordering::Relaxed);
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &attachment_id,
                false,
                false,
                &formal.to_string_lossy(),
            ))
            .unwrap();
        insert_file_conflict(
            &service,
            &attachment_id,
            &object_key,
            &formal,
            "remote-v1",
            "file_conflict",
        );

        assert!(
            service
                .resolve_conflict_take_remote(
                    &attachment_id,
                    TEST_TARGET_FINGERPRINT,
                    "file_conflict"
                )
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&formal).unwrap(), b"local choice");
        assert_conflict_remains(&service, &attachment_id, "file_conflict");
        assert!(no_temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn recheck_conflict_equal_content_resolves_and_different_content_refreshes_snapshot() {
        let dir = temp_test_dir("recheck-conflict");
        let attachment_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{attachment_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"same bytes").unwrap();
        let backend = TestBackend::new();
        backend.put_object(&object_key, b"same bytes", "remote-v1");
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &attachment_id,
                false,
                false,
                &formal.to_string_lossy(),
            ))
            .unwrap();
        insert_file_conflict(
            &service,
            &attachment_id,
            &object_key,
            &formal,
            "stale-v0",
            "file_conflict",
        );

        assert!(
            service
                .recheck_conflict(&attachment_id, TEST_TARGET_FINGERPRINT, "file_conflict")
                .await
                .unwrap()
        );
        assert!(
            service
                .db
                .get_attachment_file_conflicts(&attachment_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            service
                .db
                .get_attachment_file_baseline(&attachment_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .unwrap()
                .remote_version,
            "remote-v1"
        );

        std::fs::write(&formal, b"new local bytes").unwrap();
        insert_file_conflict(
            &service,
            &attachment_id,
            &object_key,
            &formal,
            "remote-v1",
            "file_conflict",
        );
        assert!(
            !service
                .recheck_conflict(&attachment_id, TEST_TARGET_FINGERPRINT, "file_conflict")
                .await
                .unwrap()
        );
        let conflict = service
            .db
            .get_attachment_file_conflicts(&attachment_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(conflict.remote_version, "remote-v1");
        assert_eq!(conflict.local_sha256, compute_file_hash(&formal).unwrap());
        assert!(no_temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn recheck_conflict_download_failure_keeps_conflict_and_cleans_temp() {
        let dir = temp_test_dir("recheck-conflict-download-failure");
        let attachment_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{attachment_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local choice").unwrap();
        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote choice", "remote-v1");
        backend.fail_download.store(true, Ordering::Relaxed);
        let service = create_test_service(&dir, backend);
        service
            .db
            .insert_attachment(&sample_attachment(
                &attachment_id,
                false,
                false,
                &formal.to_string_lossy(),
            ))
            .unwrap();
        insert_file_conflict(
            &service,
            &attachment_id,
            &object_key,
            &formal,
            "remote-v1",
            "file_conflict",
        );

        assert!(
            service
                .recheck_conflict(&attachment_id, TEST_TARGET_FINGERPRINT, "file_conflict")
                .await
                .is_err()
        );
        assert_conflict_remains(&service, &attachment_id, "file_conflict");
        assert!(no_temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_equal_content_establishes_baseline_without_replacing_local_file() {
        // 计数语义：两端一致仅建立 baseline，未发生下载替换，计入 skipped
        let dir = temp_test_dir("first-seen-equal");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"same content").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"same content", "remote-v1");

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        // 策略禁止变更：既有对象的安全恢复（Download）不受上传/删除开关限制
        let summary = service.sync_file_round("test-round").await.unwrap();

        assert_eq!(
            summary.preflight,
            FilePreflight::Ready {
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
            }
        );
        assert_eq!(summary.skipped, 1, "两端一致仅建立 baseline，计入 skipped");
        assert_eq!(summary.downloaded, 0);
        assert_eq!(summary.unknown_divergence, 0);
        assert_eq!(summary.failed, 0);
        // 正式文件字节完全不变
        assert_eq!(std::fs::read(&formal).unwrap(), b"same content");
        // 当前库 baseline 建立，remote_version/hash 正确且非空
        let baseline = service
            .db
            .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .expect("baseline 应已建立");
        assert_eq!(baseline.remote_version, "remote-v1");
        assert!(!baseline.remote_version.is_empty());
        assert_eq!(baseline.local_sha256, compute_file_hash(&formal).unwrap());
        assert!(!baseline.local_sha256.is_empty());
        assert!(baseline.local_presence);
        // 无冲突记录
        assert!(
            service
                .db
                .list_file_conflicts(TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_empty()
        );
        // 临时文件已删除
        assert!(no_temp_leftovers(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_different_content_records_unknown_divergence_without_overwrite() {
        let dir = temp_test_dir("first-seen-different");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local original").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote different", "remote-v1");

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();

        assert_eq!(summary.unknown_divergence, 1);
        assert_eq!(summary.downloaded, 0);
        assert_eq!(summary.failed, 0);
        // 正式文件逐字节不变
        assert_eq!(std::fs::read(&formal).unwrap(), b"local original");
        // 无 baseline
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        // 存在 unknown_divergence 记录，且保存了本地完整哈希与非空远端版本
        let conflicts = service
            .db
            .list_file_conflicts(TEST_TARGET_FINGERPRINT)
            .unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].reason, "unknown_divergence");
        assert_eq!(
            conflicts[0].local_sha256,
            compute_file_hash(&formal).unwrap()
        );
        assert_eq!(conflicts[0].remote_version, "remote-v1");
        // 临时文件已删除
        assert!(no_temp_leftovers(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_download_failure_keeps_local_file_and_baseline_untouched() {
        let dir = temp_test_dir("first-seen-dl-fail");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local original").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "remote-v1");
        backend.fail_download.store(true, Ordering::Relaxed);

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();

        assert_eq!(summary.failed, 1);
        assert_eq!(summary.downloaded, 0);
        assert_eq!(summary.skipped, 0);
        // 正式文件不变、无 baseline
        assert_eq!(std::fs::read(&formal).unwrap(), b"local original");
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .db
                .list_file_conflicts(TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_empty()
        );
        // 部分写入的临时文件已被尽力清理
        assert!(no_temp_leftovers(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_temp_hash_failure_keeps_local_file_and_baseline_untouched() {
        let dir = temp_test_dir("first-seen-temp-hash");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local original").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "remote-v1");
        backend.temp_as_directory.store(true, Ordering::Relaxed);

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();

        assert_eq!(summary.failed, 1);
        assert_eq!(summary.downloaded, 0);
        // 正式文件不变、无 baseline
        assert_eq!(std::fs::read(&formal).unwrap(), b"local original");
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .db
                .list_file_conflicts(TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_empty()
        );
        // 注意：temp 位置是目录而非普通文件，“尽力清理”只负责普通临时文件，
        // 此处不断言该目录被移除

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_local_state_change_during_comparison_prevents_overwrite() {
        let dir = temp_test_dir("first-seen-state-change");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local original").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote different", "remote-v1");
        // 下载期间把本地正式文件替换为空目录，模拟比较期间文件状态变化
        *backend.corrupt_local_path.lock().unwrap() = Some(formal.clone());

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();

        assert_eq!(summary.unknown_divergence, 1);
        assert_eq!(summary.skipped, 0);
        assert_eq!(summary.downloaded, 0);
        // 正式路径未被写入任何远端字节：仍是测试注入的空目录
        assert!(formal.is_dir());
        assert_eq!(std::fs::read_dir(&formal).unwrap().count(), 0);
        // 无 baseline
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_baseline_write_failure_is_not_counted_as_success() {
        // 场景：本地正式文件与远端对象内容一致，但 baseline 写入数据库失败
        //（下载完成后将数据库所在目录设为只读，SQLite 无法创建 journal，写入失败），
        // 必须计为 failed，不得替换正式文件、不得推进 baseline。
        let dir = temp_test_dir("first-seen-db-fail");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("attach").join("paper.pdf");
        std::fs::create_dir_all(dir.join("attach")).unwrap();
        std::fs::write(&formal, b"same content").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"same content", "remote-v1");
        // 数据库文件放在 dir 根下（附件目录在子目录，保持可写以便临时文件创建）
        *backend.readonly_dir.lock().unwrap() = Some(dir.clone());

        let service = create_file_backed_test_service(
            &dir.join("attach"),
            &dir.join("lumen-test.db"),
            backend,
        );
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let summary = service
            .sync_file_round("test-round")
            .await
            .expect("轮次本身应完成，单对象失败不阻断");

        // 两端内容一致但 baseline 写入失败：不得计为成功
        assert_eq!(summary.failed, 1, "baseline 写入失败必须计为 failed");
        assert_eq!(summary.skipped, 0);
        assert_eq!(summary.downloaded, 0);
        // 正式文件不替换
        assert_eq!(std::fs::read(&formal).unwrap(), b"same content");
        // baseline 未推进
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        // A failed metadata commit retains downloaded bytes for recovery.
        let retained: Vec<_> = std::fs::read_dir(dir.join("attach"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp."))
            .collect();
        assert!(!retained.is_empty());
        assert!(
            retained
                .iter()
                .all(|e| std::fs::read(e.path()).unwrap() == b"same content")
        );

        // 恢复目录权限以便清理
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        }
        #[cfg(windows)]
        {
            if let Ok(meta) = std::fs::metadata(&dir) {
                let mut perms = meta.permissions();
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(&dir, perms);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_empty_remote_version_fails_without_overwrite_or_baseline() {
        let dir = temp_test_dir("first-seen-empty-version");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local original").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "remote-v1");
        backend.empty_remote_version.store(true, Ordering::Relaxed);

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();

        // 空版本视为不确定：failed 加一，零覆盖、零 baseline
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.downloaded, 0);
        assert_eq!(summary.skipped, 0);
        assert_eq!(std::fs::read(&formal).unwrap(), b"local original");
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .db
                .list_file_conflicts(TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_empty()
        );
        // 临时文件已删除
        assert!(no_temp_leftovers(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn first_seen_local_file_change_after_hash_prevents_baseline_adoption() {
        // 场景：本地正式文件在初次哈希计算与建立 baseline 之间被外部篡改，
        // 必须触发复核失败，拒绝建立 baseline，删除临时文件并计为 failed。
        let dir = temp_test_dir("first-seen-modify-after-hash");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"initial content").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"initial content", "remote-v1");

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        // 篡改本地正式文件内容
        std::fs::write(&formal, b"modified content").unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();

        // 由于本地文件内容已变，或在哈希阶段判定不匹配或复核阶段拒绝建立 baseline，
        // 最终均不得建立 baseline，临时文件必须清理
        assert_eq!(summary.downloaded, 0);
        assert_eq!(std::fs::read(&formal).unwrap(), b"modified content");
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );
        assert!(no_temp_leftovers(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prepare_attachment_fast_path_when_local_regular_file_exists() {
        let dir = temp_test_dir("prepare-fast-path");
        let att_id = uuid::Uuid::new_v4().to_string();
        let formal = dir.join("local_ready.pdf");
        std::fs::write(&formal, b"already downloaded").unwrap();

        let backend = TestBackend::new();
        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let prepared = service.prepare_attachment_for_open(&att_id).await.unwrap();
        assert_eq!(prepared.local_path, formal);
        assert_eq!(prepared.issue, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prepare_attachment_fails_when_remote_missing_and_returns_unrecoverable() {
        let dir = temp_test_dir("prepare-unrecoverable");
        let att_id = uuid::Uuid::new_v4().to_string();
        let missing_path = dir.join("non_existent.pdf");

        let backend = TestBackend::new();
        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &missing_path.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();

        let res = service.prepare_attachment_for_open(&att_id).await;
        assert!(res.is_err());
        let err_msg = res.err().unwrap().to_string();
        assert!(err_msg.contains("远端对象不存在") || err_msg.contains("无法恢复"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prepare_attachment_path_repair_when_standard_dir_has_matching_file() {
        let dir = temp_test_dir("prepare-path-repair");
        let att_id = uuid::Uuid::new_v4().to_string();
        let old_missing = dir.join("old_dir").join("repaired.pdf");
        let standard_file = dir.join("repaired.pdf");
        std::fs::write(&standard_file, b"content for repair").unwrap();
        let file_hash = compute_file_hash(&standard_file).unwrap();

        let backend = TestBackend::new();
        let object_key = format!("objects/v1/{att_id}");
        backend.put_object(&object_key, b"content for repair", "v1");

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &old_missing.to_string_lossy());
        att.file_name = "repaired.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();

        // 建立预先的 baseline
        let baseline = AttachmentFileBaseline {
            attachment_id: att_id.clone(),
            target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
            object_key: object_key.clone(),
            remote_version: "v1".to_string(),
            local_sha256: file_hash.clone(),
            local_presence: true,
            last_success_at: 1000,
        };
        service
            .db
            .upsert_attachment_file_baseline(&baseline)
            .unwrap();

        let prepared = service.prepare_attachment_for_open(&att_id).await.unwrap();
        assert_eq!(prepared.local_path, standard_file);
        assert_eq!(prepared.issue, None);

        // 验证数据库内附件路径已被修复为标准目录文件
        let updated_att = service.db.get_attachment(&att_id).unwrap().unwrap();
        assert_eq!(
            updated_att.file_path,
            standard_file.to_string_lossy().to_string()
        );
        assert_eq!(updated_att.hash, Some(file_hash));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prepare_attachment_prevents_overwrite_when_file_reappears_during_download() {
        let dir = temp_test_dir("prepare-concurrent-reappear");
        let att_id = uuid::Uuid::new_v4().to_string();
        let target_path = dir.join("reappear.pdf");
        let object_key = format!("objects/v1/{att_id}");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote new version", "v2");
        *backend.concurrent_write.lock().unwrap() =
            Some((target_path.clone(), b"concurrent local file".to_vec()));

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &target_path.to_string_lossy());
        att.file_name = "reappear.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();

        // 在准备前目标文件尚不存在
        assert!(!target_path.exists());

        // 触发准备：应在下载期间由 backend 触发并发写入，从而在替换前检测到目标路径出现普通文件且哈希不一致，阻止覆盖并报错
        let res = service.prepare_attachment_for_open(&att_id).await;
        assert!(res.is_err());
        assert_eq!(
            std::fs::read(&target_path).unwrap(),
            b"concurrent local file"
        );
        assert!(no_temp_leftovers(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn on_demand_round_registers_pending_download_and_unrecoverable_is_counted() {
        let dir = temp_test_dir("on-demand-pending");
        let att_id1 = uuid::Uuid::new_v4().to_string();
        let att_id2 = uuid::Uuid::new_v4().to_string();

        let backend = TestBackend::new();
        let object_key1 = format!("objects/v1/{att_id1}");
        backend.put_object(&object_key1, b"remote content 1", "v1");

        let service = create_test_service(&dir, backend);
        service.set_on_demand(true);

        // att1: 本地缺失、远端存在 -> on-demand 下记录 pending download
        let mut att1 = sample_attachment(
            &att_id1,
            false,
            false,
            &dir.join("missing1.pdf").to_string_lossy(),
        );
        att1.literature_id = "lit-1".to_string();
        service.db.insert_attachment(&att1).unwrap();

        service
            .db
            .insert_literature(&models::create_literature(
                "lit-2",
                "Second paper",
                models::LiteratureType::Article,
            ))
            .unwrap();
        // att2: 本地缺失、远端缺失 -> UnrecoverableMissing
        let mut att2 = sample_attachment(
            &att_id2,
            false,
            false,
            &dir.join("missing2.pdf").to_string_lossy(),
        );
        att2.literature_id = "lit-2".to_string();
        service.db.insert_attachment(&att2).unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.pending_download, 1);
        assert_eq!(summary.unrecoverable_missing, 1);
        assert_eq!(summary.downloaded, 0);

        // 检查 pending 记录
        let pending = service
            .db
            .get_pending_download(&att_id1, TEST_TARGET_FINGERPRINT)
            .unwrap();
        assert!(pending.is_some());
        assert_eq!(pending.unwrap().remote_version, "v1");

        // 检查诊断接口
        let issue1 = service.get_attachment_sync_issue(&att_id1).await.unwrap();
        assert_eq!(issue1, Some(AttachmentSyncIssue::PendingDownload));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prepare_attachment_downloads_remote_new_version_instead_of_returning_old_candidate() {
        // 候选文件哈希与 baseline 一致，但远端版本更新：必须继续下载远端新版，
        // 不得把旧候选文件当成准备完成的结果。
        let dir = temp_test_dir("prepare-path-repair-remote-newer");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let old_missing = dir.join("old_dir").join("paper.pdf");
        let candidate = dir.join("paper.pdf");
        std::fs::write(&candidate, b"old content").unwrap();
        let candidate_hash = compute_file_hash(&candidate).unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote new content", "v2");

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &old_missing.to_string_lossy());
        att.file_name = "paper.pdf".to_string();
        att.version = 5;
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "v1".to_string(),
                local_sha256: candidate_hash,
                local_presence: true,
                last_success_at: 1000,
            })
            .unwrap();

        let prepared = service.prepare_attachment_for_open(&att_id).await.unwrap();
        assert_eq!(prepared.local_path, candidate);
        assert_eq!(std::fs::read(&candidate).unwrap(), b"remote new content");

        let baseline = service
            .db
            .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "v2");
        assert_eq!(
            baseline.local_sha256,
            compute_file_hash(&candidate).unwrap()
        );

        // 路径修复不得改变 version / is_dirty / is_deleted
        let updated = service.db.get_attachment(&att_id).unwrap().unwrap();
        assert_eq!(updated.version, 5);
        assert!(!updated.is_dirty);
        assert!(!updated.is_deleted);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prepare_attachment_rejects_pending_object_key_mismatch_and_keeps_record() {
        let dir = temp_test_dir("prepare-pending-key-mismatch");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "v1");

        let db_path = dir.join("library.db");
        let service = create_file_backed_test_service(&dir, &db_path, backend);
        let att = sample_attachment(
            &att_id,
            false,
            false,
            &dir.join("gone.pdf").to_string_lossy(),
        );
        service.db.insert_attachment(&att).unwrap();
        // 构造对象键不匹配的损坏 pending：先为另一个附件登记，再把记录迁移到本附件
        let wrong_owner = uuid::Uuid::new_v4().to_string();
        service
            .db
            .upsert_pending_download(&AttachmentPendingDownload {
                attachment_id: wrong_owner.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: format!("objects/v1/{wrong_owner}"),
                remote_version: "v1".to_string(),
                created_at: 100,
            })
            .unwrap();
        // 失败注入留在测试内，不为它暴露生产数据库接口。
        rusqlite::Connection::open(&db_path)
            .unwrap()
            .execute(
                "UPDATE file_sync_downloads SET attachment_id = ?1 WHERE attachment_id = ?2",
                [&att_id, &wrong_owner],
            )
            .unwrap();

        let res = service.prepare_attachment_for_open(&att_id).await;
        assert!(res.is_err());
        assert_eq!(
            classify_prepare_attachment_error(&res.unwrap_err()),
            PrepareAttachmentErrorKind::InvalidState
        );
        // 损坏记录必须保留，等待人工/后续轮次处理
        assert!(
            service
                .db
                .get_pending_download(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_some()
        );
        assert!(no_temp_leftovers(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prepare_attachment_updates_stale_pending_version_before_download() {
        let dir = temp_test_dir("prepare-pending-version-stale");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote new content", "v2");

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(
            &att_id,
            false,
            false,
            &dir.join("gone.pdf").to_string_lossy(),
        );
        att.file_name = "paper.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .upsert_pending_download(&AttachmentPendingDownload {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "v1".to_string(),
                created_at: 100,
            })
            .unwrap();

        let prepared = service.prepare_attachment_for_open(&att_id).await.unwrap();
        assert_eq!(
            std::fs::read(&prepared.local_path).unwrap(),
            b"remote new content"
        );
        // 恢复成功后只清理当前库的 pending
        assert!(
            service
                .db
                .get_pending_download(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_001_executor_cas_update_advances_baseline_with_uploaded_hash() {
        let dir = temp_test_dir("file001-update-ok");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"new local pdf content").unwrap();
        let new_hash = compute_file_hash(&formal).unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"old remote content", "remote-v1");

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "remote-v1".to_string(),
                local_sha256: "stale-old-hash".to_string(),
                local_presence: true,
                last_success_at: 1,
            })
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();

        assert_eq!(summary.uploaded, 1, "条件更新应计入 uploaded");
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.conflicts, 0);
        let baseline = service
            .db
            .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .expect("baseline 应存在");
        assert_eq!(baseline.remote_version, "remote-v1+upd");
        assert_eq!(baseline.local_sha256, new_hash);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_001_executor_version_conflict_persists_conflict_and_keeps_baseline() {
        let dir = temp_test_dir("file001-update-conflict");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local edited").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "remote-v1");
        backend.update_force_conflict.store(true, Ordering::Relaxed);

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "remote-v1".to_string(),
                local_sha256: "stale-old-hash".to_string(),
                local_presence: true,
                last_success_at: 1,
            })
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.conflicts, 1);
        assert_eq!(summary.uploaded, 0);
        let baseline = service
            .db
            .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "remote-v1");
        assert_eq!(baseline.local_sha256, "stale-old-hash");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_001_executor_unsupported_backend_fails_without_baseline_advance() {
        let dir = temp_test_dir("file001-update-unsupported");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"local edited for unsupported").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "remote-v1");
        backend.update_unsupported.store(true, Ordering::Relaxed);

        let service = create_test_service(&dir, backend);
        let att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "remote-v1".to_string(),
                local_sha256: "stale-old-hash".to_string(),
                local_presence: true,
                last_success_at: 1,
            })
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.failed, 1, "Unsupported 必须计为失败，零覆盖");
        assert_eq!(summary.uploaded, 0);
        let baseline = service
            .db
            .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "remote-v1");
        assert_eq!(baseline.local_sha256, "stale-old-hash");
        assert_eq!(
            std::fs::read(&formal).unwrap(),
            b"local edited for unsupported"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_002_regular_download_replaces_when_target_still_missing() {
        let dir = temp_test_dir("file002-missing-ok");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote bytes", "remote-v1");

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        att.file_name = "paper.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.downloaded, 1);
        assert_eq!(summary.failed, 0);
        assert_eq!(std::fs::read(&formal).unwrap(), b"remote bytes");
        let baseline = service
            .db
            .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "remote-v1");
        assert_eq!(baseline.local_sha256, compute_file_hash(&formal).unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_002_download_uses_flat_root_and_preserves_same_name_file() {
        let dir = temp_test_dir("file002-flat-collision");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let collision = dir.join("paper.pdf");
        let missing_path = dir.join("missing").join("paper.pdf");
        std::fs::write(&collision, b"unrelated local file").unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote attachment", "remote-v1");
        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &missing_path.to_string_lossy());
        att.file_name = "paper.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.downloaded, 1);
        assert_eq!(summary.failed, 0);
        assert_eq!(std::fs::read(&collision).unwrap(), b"unrelated local file");
        let expected_download = dir.join(format!("paper_{att_id}.pdf"));
        assert_eq!(
            std::fs::read(&expected_download).unwrap(),
            b"remote attachment"
        );
        let persisted = service.db.get_attachment(&att_id).unwrap().unwrap();
        assert_eq!(persisted.file_path, expected_download.to_string_lossy());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_002_regular_download_rejects_version_mismatch_after_list() {
        let dir = temp_test_dir("file002-version-mismatch");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote bytes", "remote-v1");
        // list 看到 remote-v1，download 返回另一版本 → 必须拒绝采用
        *backend.download_version_override.lock().unwrap() = Some("remote-v9".to_string());

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        att.file_name = "paper.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.downloaded, 0);
        assert!(!formal.exists(), "版本不一致不得写入正式文件");
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_002_regular_download_blocks_overwrite_when_target_appears_different() {
        let dir = temp_test_dir("file002-reappear-diff");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote bytes", "remote-v1");
        *backend.concurrent_write.lock().unwrap() =
            Some((formal.clone(), b"concurrent different".to_vec()));

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        att.file_name = "paper.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.conflicts + summary.unknown_divergence, 1);
        assert_eq!(summary.downloaded, 0);
        assert_eq!(
            std::fs::read(&formal).unwrap(),
            b"concurrent different",
            "并发出现的不同内容不得被覆盖"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_002_regular_download_adopts_same_content_without_fake_conflict() {
        let dir = temp_test_dir("file002-same-content");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"same remote bytes", "remote-v1");
        *backend.concurrent_write.lock().unwrap() =
            Some((formal.clone(), b"same remote bytes".to_vec()));

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        att.file_name = "paper.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.skipped, 1, "相同内容竞态应采用现有文件");
        assert_eq!(summary.conflicts, 0);
        assert_eq!(summary.unknown_divergence, 0);
        assert_eq!(summary.failed, 0);
        assert_eq!(std::fs::read(&formal).unwrap(), b"same remote bytes");
        let baseline = service
            .db
            .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
            .unwrap()
            .expect("相同内容应建立 baseline");
        assert_eq!(baseline.remote_version, "remote-v1");
        assert_eq!(baseline.local_sha256, compute_file_hash(&formal).unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_002_regular_download_corrupt_target_during_download_is_unknown() {
        let dir = temp_test_dir("file002-corrupt-target");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");
        let formal = dir.join("paper.pdf");
        std::fs::write(&formal, b"old local").unwrap();
        let old_hash = compute_file_hash(&formal).unwrap();

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote bytes", "remote-v1");
        // 下载期间把目标换成目录
        *backend.corrupt_local_path.lock().unwrap() = Some(formal.clone());

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(&att_id, false, false, &formal.to_string_lossy());
        att.file_name = "paper.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "remote-v0".to_string(),
                local_sha256: old_hash,
                local_presence: true,
                last_success_at: 1,
            })
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        // 目标变为目录：未知分歧，不覆盖
        assert_eq!(summary.unknown_divergence, 1);
        assert_eq!(summary.downloaded, 0);
        assert!(formal.is_dir());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_003_executor_conditional_delete_when_baseline_matches() {
        let dir = temp_test_dir("file003-del-ok");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "remote-v1");

        let service = create_test_service(&dir, backend);
        let mut att = sample_attachment(
            &att_id,
            true,
            false,
            &dir.join("gone.pdf").to_string_lossy(),
        );
        att.file_name = "gone.pdf".to_string();
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "remote-v1".to_string(),
                local_sha256: "h".to_string(),
                local_presence: true,
                last_success_at: 1,
            })
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.deleted, 1);
        assert_eq!(summary.conflicts, 0);
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn file_003_executor_deletes_current_remote_despite_stale_baseline() {
        let dir = temp_test_dir("file003-del-conflict");
        let att_id = uuid::Uuid::new_v4().to_string();
        let object_key = format!("objects/v1/{att_id}");

        let backend = TestBackend::new();
        backend.put_object(&object_key, b"remote content", "remote-v2");
        // Explicit deletion uses the current list version, not the old baseline.
        let service = create_test_service(&dir, backend);
        let att = sample_attachment(
            &att_id,
            true,
            false,
            &dir.join("gone.pdf").to_string_lossy(),
        );
        service.db.insert_attachment(&att).unwrap();
        service
            .db
            .set_synced_version(
                database::SyncEntityType::Attachment,
                &database::SyncEntityKey::Id(att_id.clone()),
                1,
            )
            .unwrap();
        service
            .db
            .upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.clone(),
                target_fingerprint: TEST_TARGET_FINGERPRINT.to_string(),
                object_key: object_key.clone(),
                remote_version: "remote-v1".to_string(),
                local_sha256: "h".to_string(),
                local_presence: true,
                last_success_at: 1,
            })
            .unwrap();

        let summary = service.sync_file_round("test-round").await.unwrap();
        assert_eq!(summary.deleted, 1);
        assert_eq!(summary.conflicts, 0);
        // Completed deletion clears the old baseline.
        assert!(
            service
                .db
                .get_attachment_file_baseline(&att_id, TEST_TARGET_FINGERPRINT)
                .unwrap()
                .is_none()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
