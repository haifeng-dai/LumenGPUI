//! 数据库层
//!
//! 本地 SQLite CRUD + MySQL 原子读写。同步编排与冲突策略位于 services。

pub mod mysql;
pub mod sqlite;
pub mod state;
pub mod sync_download;
pub mod sync_upload;

pub use mysql::MySqlManager;
pub use mysql::{
    RelationAuthor, RelationFolder, RelationTag, RemoteAnnotationPayload, SyncEntityPayload,
    VersionedWriteResult,
};
pub use sqlite::{
    Database, DatabaseSyncSummary, LocalSyncState, SyncConflict, SyncEntityKey, SyncEntityType,
    canonical_key, decode_relation_key,
};
pub use state::LocalStateManager;
pub use sync_download::{DownloadApplyOutcome, RemoteRecord};
pub use sync_upload::{LocalDirtyRecord, UploadConfirmation};
