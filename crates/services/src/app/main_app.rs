use crate::ai_chat::AiAppService;
use crate::analysis::CCFService;
use crate::citation_export::CitationExportService;
use crate::context::AppContext;
use crate::domains::{
    AttachmentDomainService, ConfigDomainService, DuplicateReviewDomainService,
    LiteratureDomainService, MetadataFetchDomainService, SubscriptionDomainService,
};
use crate::feed::FeedService;
use crate::feed::FetcherService;
use crate::library::{AttachmentService, FolderService, LiteratureService, TagService};
use crate::sync::SyncService;
use crate::sync::SyncStateInner;
use crate::translation::TranslationAppService;
use database::Database;
use file::LocalFileManager;
use models::config::AppConfig;
use std::sync::{Arc, Mutex};

mod core;
mod delegates;

pub use crate::domains::{
    BatchRenameSaveError, BatchRenameSummary, LiteratureMergeFailure, LiteratureMergeStage,
    SyncConflictReferences,
};

/// 主应用组合门面
///
/// 持有共享基础设施组合根 `ctx`、各非同步领域服务与既有同步服务门面；
/// 非同步业务实现全部下沉至 `crate::domains::*`，本结构仅保留薄委托与同步协调入口。
pub struct MainApp {
    /// 共享基础设施组合根（所有内部基础设施访问统一经由 `ctx`）
    pub ctx: Arc<AppContext>,
    /// 同步状态（跨线程共享）
    pub sync_state: Arc<Mutex<SyncStateInner>>,
    /// OPS-001: 危险维护操作二次确认槽 (op_id, Instant)
    pub dangerous_op_confirm: Mutex<Option<(String, std::time::Instant)>>,
    /// 应用配置（指向 `ctx` 内同一把锁，供过渡期外部调用与只读同步入口兼容使用）
    pub config: Arc<Mutex<AppConfig>>,
    /// 文献、文件夹、笔记与备份领域服务
    pub literature_domain: Arc<LiteratureDomainService>,
    /// 附件与本地文件管理领域服务
    pub attachment_domain: Arc<AttachmentDomainService>,
    /// 订阅源与订阅条目领域服务
    pub subscription_domain: Arc<SubscriptionDomainService>,
    /// 外部元数据抓取领域服务
    pub metadata_fetch_domain: Arc<MetadataFetchDomainService>,
    /// 查重、合并与元数据审核领域服务
    pub duplicate_review_domain: Arc<DuplicateReviewDomainService>,
    /// 非同步配置与语言/翻译引擎预览领域服务
    pub config_domain: Arc<ConfigDomainService>,
    /// 文献底层服务（过渡兼容）
    pub literature_service: Arc<LiteratureService>,
    /// 文件夹底层服务（过渡兼容）
    pub folder_service: Arc<FolderService>,
    /// 订阅底层服务（过渡兼容）
    pub feed_service: Arc<FeedService>,
    /// 标签底层服务（过渡兼容）
    pub tag_service: Arc<TagService>,
    /// 附件底层服务（过渡兼容）
    pub attachment_service: Arc<AttachmentService>,
    /// 数据库（指向 `ctx.db()` 的过渡兼容句柄）
    pub db: Arc<Database>,
    /// 本地文件管理器（指向 `ctx.file_manager()` 的过渡兼容句柄）
    pub file_manager: LocalFileManager,
    /// 存储与同步管理器 (持久化)
    pub sync_service: Arc<SyncService>,
    /// 解析管理器（过渡兼容）
    pub fetcher_service: Arc<FetcherService>,
    /// 引用导出领域服务
    pub citation_export_service: Arc<CitationExportService>,
    /// CCF 分级管理器
    pub ccf_service: Arc<CCFService>,
    /// 本地 UI 状态 (内存中，指向 `ctx.local_state()` 的过渡兼容句柄)
    pub local_state: Arc<std::sync::RwLock<models::local_state::AppUiState>>,
    /// 本地状态管理器 (数据库，指向 `ctx.local_state_manager()` 的过渡兼容句柄)
    pub local_state_manager: Arc<database::state::LocalStateManager>,
    /// 翻译领域服务
    pub translation_service: Arc<TranslationAppService>,
    /// AI 领域服务（后端配置、文献摘要与 PDF 聊天）
    pub ai_service: Arc<AiAppService>,
    /// 跨线程通知通道发送端（指向 `ctx.refresh_tx()` 的过渡兼容句柄）
    pub refresh_tx: Arc<Mutex<Option<tokio::sync::broadcast::Sender<crate::notify::RefreshMsg>>>>,
}
