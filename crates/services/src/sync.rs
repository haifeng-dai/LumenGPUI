//! 独立数据库/附件请求按提交顺序执行，共用本机协调锁。
//!
//! `engine` 管理自动同步、显式覆盖确认与开发维护入口；
//! `crate::database_sync` 管理数据库首次覆盖和版本增量同步；
//! `attachments` 管理文件库探测、条件传输与本地基线；
//! `progress` 保存数据库、文件的独立状态和聚合提示。
//!
//! 通过注入的纯通知闭包发送 DataChanged / UiChanged，不依赖 GPUI。

pub mod attachments;
pub(crate) mod diagnostics;
mod engine;
pub(crate) mod error;
mod landing;
pub(crate) mod progress;

pub use attachments::{
    PrepareAttachmentErrorKind, PreparedAttachment, classify_prepare_attachment_error,
};
pub use engine::SyncService;
pub use error::SyncError;
pub use progress::{
    DatabaseSyncStatus, FileSyncErrorKind, FileSyncStatus, FileSyncSummaryView, SyncCompositeFlags,
    SyncStateInner,
};
