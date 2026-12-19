//! 非同步领域服务集合。
//!
//! 每个领域服务通过构造注入共享基础设施组合根 `Arc<AppContext>` 及必要的底层服务，
//! 彻底解耦 `MainApp` 上帝对象，不依赖任何 UI 框架（GPUI）。

pub mod attachment;
pub mod config;
pub mod duplicate_review;
pub mod literature;
pub mod metadata_fetch;
pub mod subscription;

pub use attachment::AttachmentDomainService;
pub use config::ConfigDomainService;
pub use duplicate_review::{
    ComparisonField, DuplicateReviewDomainService, LiteratureMergeFailure, LiteratureMergeStage,
    SyncConflictReferences, apply_comparison_fields, apply_comparison_fields_to, comparison_fields,
};
pub use literature::{
    BatchRenameSaveError, BatchRenameSummary, LiteratureDomainService, resolve_smart_targets,
};
pub use metadata_fetch::MetadataFetchDomainService;
pub use subscription::SubscriptionDomainService;
