use crate::ai_chat::AiAppService;
use crate::analysis::CCFService;
use crate::citation_export::CitationExportService;
use crate::context::AppContext;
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
mod data;
mod files;
mod library_backup;
mod literature;
mod merge;
mod review;
mod smart;
mod subscription;

pub use literature::{BatchRenameSaveError, BatchRenameSummary};
pub use merge::{LiteratureMergeFailure, LiteratureMergeStage};
pub use review::SyncConflictReferences;

/// 主应用控制器
///
/// 负责协调数据、UI 和业务逻辑
pub struct MainApp {
    /// 共享基础设施组合根（所有内部基础设施访问统一经由 `ctx`）
    pub ctx: Arc<AppContext>,
    /// 同步状态（跨线程共享）
    pub sync_state: Arc<Mutex<SyncStateInner>>,
    /// OPS-001: 危险维护操作二次确认槽 (op_id, Instant)
    pub dangerous_op_confirm: Mutex<Option<(String, std::time::Instant)>>,
    /// A background duplicate merge survives its UI session; a new session cannot overlap it.
    duplicate_merge_lock: Mutex<()>,
    /// 应用配置（指向 `ctx` 内同一把锁，供过渡期外部调用与只读同步入口兼容使用）
    pub config: Arc<Mutex<AppConfig>>,
    /// 设置窗口的临时语言预览。只影响 UI 读取，绝不写入正式配置或同步候选。
    language_preview: Mutex<Option<String>>,
    /// 文献服务
    pub literature_service: Arc<LiteratureService>,
    /// 文件夹服务
    pub folder_service: Arc<FolderService>,
    /// 订阅服务
    pub feed_service: Arc<FeedService>,
    /// 标签服务
    pub tag_service: Arc<TagService>,
    /// 附件服务
    pub attachment_service: Arc<AttachmentService>,
    /// 数据库（指向 `ctx.db()` 的过渡兼容句柄）
    pub db: Arc<Database>,
    /// 本地文件管理器（指向 `ctx.file_manager()` 的过渡兼容句柄）
    pub file_manager: LocalFileManager,
    /// 存储与同步管理器 (持久化)
    pub sync_service: Arc<SyncService>,
    /// 解析管理器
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
