//! 同步状态类型（跨线程共享，从 Tokio 写入，UI 读取）
//!
//! 原定义于 `lumen` 的 `MainApp`，随同步编排一并下沉到 `services::sync`，
//! 使 `MainApp` 只持有 `Arc<Mutex<SyncStateInner>>` 引用而不再定义该类型。

use crate::sync::attachments::FileLibraryPreflight;

/// 脱敏的文件同步错误类别。
///
/// 禁止携带路径、文件名、object key、URL、版本、hash、账号或 Token。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSyncErrorKind {
    /// 后端未启用或配置不可用
    BackendDisabled,
    /// 远端清单（list）获取失败或返回不确定结果
    ListFailed,
    /// 文件库探测失败（网络/解析）
    PreflightFailed,
    /// 传输阶段存在失败对象
    TransferFailed,
    /// Summary 持久化失败（不得报告 Complete）
    SummaryPersistFailed,
    /// 其他内部错误
    Internal,
}

impl FileSyncErrorKind {
    /// 用于日志与持久化 `reason` 的脱敏类别字符串。
    pub fn category(self) -> &'static str {
        match self {
            Self::BackendDisabled => "backend_disabled",
            Self::ListFailed => "list_failed",
            Self::PreflightFailed => "preflight_failed",
            Self::TransferFailed => "transfer_failed",
            Self::SummaryPersistFailed => "summary_persist_failed",
            Self::Internal => "internal",
        }
    }
}

/// 文件同步独立状态。
///
/// 与数据库状态分开保存与展示，禁止互相覆盖。
/// `InitializationRequired` / `UnidentifiedRemote` /
/// `NeedsRecheck` / `Disabled` 与 `FileLibraryPreflight` 一一对应，
/// 由 `from_preflight` 固定映射（测试锁定）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSyncStatus {
    Idle,
    Disabled,
    Syncing,
    Complete,
    PartialFailure,
    /// STATE-001: 存在冲突/未知分歧/无法恢复对象，需要用户关注
    NeedsAttention,
    /// 存在待处理记录或按需下载，不得显示 Complete
    Waiting,
    Error(FileSyncErrorKind),
    NeedsRecheck,
    InitializationRequired,
    UnidentifiedRemote,
}

impl FileSyncStatus {
    /// `FileLibraryPreflight` → 文件状态的唯一映射。
    ///
    /// `Ready` 在探测成功但轮次尚未完成时仍是 `Syncing`；
    /// 最终 Complete/PartialFailure 由协调器按轮次结果收敛。
    pub(crate) fn from_preflight(preflight: &FileLibraryPreflight) -> Self {
        match preflight {
            FileLibraryPreflight::BackendDisabled => Self::Disabled,
            FileLibraryPreflight::InitializationRequired => Self::InitializationRequired,
            FileLibraryPreflight::UnidentifiedRemote => Self::UnidentifiedRemote,
            // ID 只用于判定，不进入状态（脱敏）
            FileLibraryPreflight::Ready { .. } => Self::Syncing,
            // 原始错误信息不进入状态（脱敏）
            FileLibraryPreflight::Error(_) => Self::Error(FileSyncErrorKind::PreflightFailed),
        }
    }

    /// 持久化 `state` 字段使用的脱敏类别字符串。
    pub fn state_name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Disabled => "disabled",
            Self::Syncing => "syncing",
            Self::Complete => "complete",
            Self::PartialFailure => "partial_failure",
            Self::NeedsAttention => "needs_attention",
            Self::Waiting => "waiting",
            Self::Error(_) => "error",
            Self::NeedsRecheck => "needs_recheck",
            Self::InitializationRequired => "initialization_required",
            Self::UnidentifiedRemote => "unidentified_remote",
        }
    }

    /// 由持久化的 `state` / `reason` 还原类型化状态。
    ///
    /// 未知类别返回 `None`（由调用方视为损坏，不得静默降级为 Idle）。
    pub fn from_state_name(state: &str, reason: Option<&str>) -> Option<Self> {
        let status = match state {
            "idle" => Self::Idle,
            "disabled" => Self::Disabled,
            "syncing" => Self::Syncing,
            "complete" => Self::Complete,
            "partial_failure" => Self::PartialFailure,
            "needs_attention" => Self::NeedsAttention,
            "waiting" => Self::Waiting,
            "needs_recheck" | "waiting_for_database_setup" | "waiting_for_database_identity" => {
                Self::NeedsRecheck
            }
            "initialization_required" => Self::InitializationRequired,
            "unidentified_remote" => Self::UnidentifiedRemote,
            "identity_mismatch" => Self::NeedsRecheck,
            "error" => Self::Error(match reason {
                Some("backend_disabled") => FileSyncErrorKind::BackendDisabled,
                Some("list_failed") => FileSyncErrorKind::ListFailed,
                Some("preflight_failed") => FileSyncErrorKind::PreflightFailed,
                Some("transfer_failed") => FileSyncErrorKind::TransferFailed,
                Some("summary_persist_failed") => FileSyncErrorKind::SummaryPersistFailed,
                _ => FileSyncErrorKind::Internal,
            }),
            _ => return None,
        };
        Some(status)
    }
}

/// UI-facing 只读文件同步结果视图。
///
/// UI 不得直接访问 database；services 负责从持久化 DTO 映射为类型化状态。
/// 由 `SyncService::file_sync_summary` 构造，UI 只读展示。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSyncSummaryView {
    pub uploaded: usize,
    pub downloaded: usize,
    pub deleted: usize,
    pub skipped: usize,
    pub waiting: usize,
    pub pending_download: usize,
    pub unrecoverable_missing: usize,
    pub conflicts: usize,
    pub unknown_divergence: usize,
    pub failures: usize,
    pub state: FileSyncStatus,
    pub run_id: String,
    pub file_library_id: Option<String>,
    pub updated_at: i64,
}

impl FileSyncSummaryView {
    /// 由 database 持久化 DTO 映射为类型化 UI 视图。
    ///
    /// `state` 类别无法识别时返回错误，不得静默降级为 Idle/Complete。
    pub fn from_persisted(summary: &models::file_sync::FileSyncSummary) -> anyhow::Result<Self> {
        let state = FileSyncStatus::from_state_name(&summary.state, summary.reason.as_deref())
            .ok_or_else(|| anyhow::anyhow!("未知的文件同步状态类别，拒绝降级展示"))?;
        Ok(Self {
            uploaded: summary.uploaded,
            downloaded: summary.downloaded,
            deleted: summary.deleted,
            skipped: summary.skipped,
            waiting: summary.waiting,
            pending_download: summary.pending_download,
            unrecoverable_missing: summary.unrecoverable_missing,
            conflicts: summary.conflicts,
            unknown_divergence: summary.unknown_divergence,
            failures: summary.failures,
            state,
            run_id: summary.run_id.clone(),
            file_library_id: summary.file_library_id.clone(),
            updated_at: summary.updated_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DatabaseSyncStatus {
    Idle,
    Syncing,
    NeedsSetup,
    Conflict,
    PartialFailure,
    PendingLocalChanges,
    /// DB-004: remote versions regressed; local was not overwritten.
    RemoteVersionRegression,
    Error(String),
}

/// STATE-003: 正交复合状态 flags — 与主 status 并存，避免互斥遮蔽。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncCompositeFlags {
    pub running: bool,
    pub setup_blocked: bool,
    pub partial_failure_count: usize,
    pub database_conflict_count: usize,
    pub file_conflict_count: usize,
    pub waiting_count: usize,
    pub unrecoverable_count: usize,
    pub last_error_category: Option<&'static str>,
}

impl SyncCompositeFlags {
    pub fn from_statuses(
        db: &DatabaseSyncStatus,
        file: &FileSyncStatus,
        db_conflicts: usize,
        file_conflicts: usize,
        waiting: usize,
        unrecoverable: usize,
        partial_failures: usize,
    ) -> Self {
        let setup_blocked = matches!(db, DatabaseSyncStatus::NeedsSetup)
            || matches!(
                file,
                FileSyncStatus::NeedsRecheck
                    | FileSyncStatus::InitializationRequired
                    | FileSyncStatus::UnidentifiedRemote
            );
        let running =
            matches!(db, DatabaseSyncStatus::Syncing) || matches!(file, FileSyncStatus::Syncing);
        let last_error_category = match db {
            DatabaseSyncStatus::Error(_) => Some("database_error"),
            _ => match file {
                FileSyncStatus::Error(kind) => Some(kind.category()),
                _ => None,
            },
        };
        Self {
            running,
            setup_blocked,
            partial_failure_count: partial_failures,
            database_conflict_count: db_conflicts,
            file_conflict_count: file_conflicts,
            waiting_count: waiting,
            unrecoverable_count: unrecoverable,
            last_error_category,
        }
    }

    /// 是否存在任何需要用户关注的非空 flags。
    pub fn has_attention(&self) -> bool {
        self.setup_blocked
            || self.partial_failure_count > 0
            || self.database_conflict_count > 0
            || self.file_conflict_count > 0
            || self.unrecoverable_count > 0
            || self.last_error_category.is_some()
    }
}

/// 同步状态（跨线程共享）
///
/// - `sync_status`：顶层聚合状态，由 `database_sync` 在异步任务中写入，供窗口级错误展示。
/// - `database_sync_status` / `file_sync_status`：数据库与文件各自独立真源，互不覆盖。
/// - `composite`：STATE-003 正交 flags，与主 status 并存。
#[derive(Debug, Clone)]
pub struct SyncStateInner {
    pub database_queued: bool,
    pub file_queued: bool,
    pub database_sync_status: DatabaseSyncStatus,
    /// 类型化文件同步状态（阶段 4 真源），独立于 `database_sync_status`。
    pub file_sync_status: FileSyncStatus,
    pub composite: SyncCompositeFlags,
}

impl SyncStateInner {
    pub fn new() -> Self {
        Self {
            database_queued: false,
            file_queued: false,
            database_sync_status: DatabaseSyncStatus::Idle,
            file_sync_status: FileSyncStatus::Idle,
            composite: SyncCompositeFlags::default(),
        }
    }

    /// STATE-003: 按当前主状态与计数刷新 composite flags。
    pub fn refresh_composite(
        &mut self,
        db_conflicts: usize,
        file_conflicts: usize,
        waiting: usize,
        unrecoverable: usize,
        partial_failures: usize,
    ) {
        self.composite = SyncCompositeFlags::from_statuses(
            &self.database_sync_status,
            &self.file_sync_status,
            db_conflicts,
            file_conflicts,
            waiting,
            unrecoverable,
            partial_failures,
        );
    }
}

impl Default for SyncStateInner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::file_sync::FileSyncSummary;

    // ---------- FileLibraryPreflight → FileSyncStatus 一一映射 ----------

    #[test]
    fn file_sync_status_mapping_drops_sensitive_payloads() {
        // 原始错误信息不得进入状态
        let errored = FileSyncStatus::from_preflight(&FileLibraryPreflight::Error(
            "connection refused at /secret/path".to_string(),
        ));
        assert_eq!(
            errored,
            FileSyncStatus::Error(FileSyncErrorKind::PreflightFailed)
        );
        assert!(!format!("{errored:?}").contains("/secret/path"));
    }

    // ---------- state / reason 编解码 ----------

    #[test]
    fn file_sync_status_state_name_round_trip() {
        let statuses = [
            FileSyncStatus::Idle,
            FileSyncStatus::Disabled,
            FileSyncStatus::Syncing,
            FileSyncStatus::Complete,
            FileSyncStatus::PartialFailure,
            FileSyncStatus::NeedsAttention,
            FileSyncStatus::Waiting,
            FileSyncStatus::NeedsRecheck,
            FileSyncStatus::InitializationRequired,
            FileSyncStatus::UnidentifiedRemote,
            FileSyncStatus::Error(FileSyncErrorKind::ListFailed),
            FileSyncStatus::Error(FileSyncErrorKind::SummaryPersistFailed),
        ];
        for status in statuses {
            let reason = match status {
                FileSyncStatus::Error(kind) => Some(kind.category().to_string()),
                _ => None,
            };
            let decoded =
                FileSyncStatus::from_state_name(status.state_name(), reason.as_deref()).unwrap();
            assert_eq!(decoded, status, "{status:?} 必须可 round-trip");
        }
    }

    #[test]
    fn file_sync_status_unknown_state_name_is_rejected() {
        assert!(FileSyncStatus::from_state_name("totally-unknown", None).is_none());
        // 损坏不得静默降级为 Idle/Complete
        let decoded = FileSyncStatus::from_state_name("totally-unknown", None);
        assert_ne!(decoded, Some(FileSyncStatus::Idle));
        assert_ne!(decoded, Some(FileSyncStatus::Complete));
    }

    // ---------- disposition / policy 矩阵 ----------

    #[test]
    fn state_003_composite_flags_coexist_with_primary_status() {
        let mut state = SyncStateInner::new();
        state.database_sync_status = DatabaseSyncStatus::Conflict;
        state.file_sync_status = FileSyncStatus::NeedsAttention;
        state.refresh_composite(3, 2, 4, 1, 0);
        assert_eq!(state.composite.database_conflict_count, 3);
        assert_eq!(state.composite.file_conflict_count, 2);
        assert_eq!(state.composite.waiting_count, 4);
        assert_eq!(state.composite.unrecoverable_count, 1);
        assert!(state.composite.has_attention());
        // 主 status 仍为 Conflict，不丢失
        assert_eq!(state.database_sync_status, DatabaseSyncStatus::Conflict);
        assert_eq!(state.file_sync_status, FileSyncStatus::NeedsAttention);

        state.database_sync_status = DatabaseSyncStatus::NeedsSetup;
        state.file_sync_status = FileSyncStatus::NeedsRecheck;
        state.refresh_composite(1, 0, 0, 0, 0);
        assert!(state.composite.setup_blocked);
        assert_eq!(state.composite.database_conflict_count, 1);
    }

    // ---------- 持久化 DTO → UI 视图 ----------

    fn persisted(state: &str, reason: Option<&str>) -> FileSyncSummary {
        FileSyncSummary {
            uploaded: 1,
            downloaded: 2,
            deleted: 3,
            skipped: 4,
            waiting: 5,
            pending_download: 6,
            unrecoverable_missing: 7,
            conflicts: 8,
            unknown_divergence: 9,
            failures: 10,
            state: state.to_string(),
            reason: reason.map(|r| r.to_string()),
            run_id: "run-abcd1234".to_string(),
            file_library_id: Some("flib-A".to_string()),
            updated_at: 1700000000,
        }
    }

    #[test]
    fn file_sync_summary_view_maps_all_counters_from_persisted() {
        let view =
            FileSyncSummaryView::from_persisted(&persisted("partial_failure", None)).unwrap();
        assert_eq!(view.state, FileSyncStatus::PartialFailure);
        assert_eq!(view.uploaded, 1);
        assert_eq!(view.downloaded, 2);
        assert_eq!(view.deleted, 3);
        assert_eq!(view.skipped, 4);
        assert_eq!(view.waiting, 5);
        assert_eq!(view.pending_download, 6);
        assert_eq!(view.unrecoverable_missing, 7);
        assert_eq!(view.conflicts, 8);
        assert_eq!(view.unknown_divergence, 9);
        assert_eq!(view.failures, 10);
        assert_eq!(view.run_id, "run-abcd1234");
        assert_eq!(view.file_library_id.as_deref(), Some("flib-A"));
        assert_eq!(view.updated_at, 1700000000);
    }

    #[test]
    fn file_sync_summary_view_rejects_unknown_state_instead_of_degrading() {
        let result = FileSyncSummaryView::from_persisted(&persisted("bogus-state", None));
        assert!(result.is_err(), "未知状态必须报错，不得降级展示");
    }

    #[test]
    fn file_sync_summary_view_restores_typed_error_kind() {
        let view = FileSyncSummaryView::from_persisted(&persisted(
            "error",
            Some("summary_persist_failed"),
        ))
        .unwrap();
        assert_eq!(
            view.state,
            FileSyncStatus::Error(FileSyncErrorKind::SummaryPersistFailed)
        );
    }
}
