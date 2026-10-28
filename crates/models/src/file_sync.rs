use serde::{Deserialize, Serialize};

/// 切换 WebDAV 时由用户明确选择的一次性处理方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebDavSetupDirection {
    UseLocal,
    UseRemote,
}

/// 文件同步最近一轮结果的纯持久化 DTO。
///
/// database 只负责保存/读取与 JSON round-trip，不决定状态、不裁决计数。
/// `state` / `reason` 为 services 写入的脱敏类别，禁止出现路径、文件名、
/// object key、URL、版本、hash、账号或 Token。
/// `problems` 单独保存本机定位信息供 UI 展示，不包含凭据，也不上传。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSyncSummary {
    #[serde(default)]
    pub failure: Option<crate::sync::SyncFailure>,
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
    #[serde(default)]
    pub problems: Vec<AttachmentFileProblem>,
    /// services 编码的脱敏状态类别（如 `complete` / `partial_failure` / `error`）
    pub state: String,
    /// services 编码的脱敏原因类别；成功轮次为 `None`
    pub reason: Option<String>,
    /// 本轮 run_id（与总轮次日志共用）
    pub run_id: String,
    /// 本轮本地目标指纹；后端未配置时为 `None`
    #[serde(default, alias = "file_library_id")]
    pub target_fingerprint: Option<String>,
    pub updated_at: i64,
}

/// 附件与所属文献的本机快照，供 services 规划文件传输。
///
/// 由一次查询批量返回，禁止 N+1。database 不做确认裁决。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentSyncSnapshot {
    pub literature_id: String,
    pub literature_title: String,
    pub literature_deleted: Option<bool>,
    pub id: String,
    pub version: i64,
    pub is_deleted: bool,
    pub file_path: String,
    pub file_name: String,
    pub local_file_cache: Option<LocalFileCache>,
}

/// 本机文件指纹与同一次读取得到的内容哈希，不参与远端数据库同步。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFileCache {
    pub file_size: i64,
    pub modified_secs: i64,
    pub modified_nanos: i64,
    pub sha256: String,
}

/// Local legacy data read only during auxiliary-state upgrade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyFileBinding {
    pub legacy_id: String,
    pub backend_kind: String,
    pub backend_fingerprint: String,
}

/// 附件在本地配置目标下的基准线状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentFileBaseline {
    pub attachment_id: String,
    pub target_fingerprint: String,
    pub object_key: String,
    pub remote_version: String,
    pub local_sha256: String,
    pub local_presence: bool,
    pub last_success_at: i64,
}

/// 附件文件对象冲突 / 未知版本分歧记录
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentFileConflict {
    pub attachment_id: String,
    pub target_fingerprint: String,
    pub object_key: String,
    pub remote_version: String,
    pub local_sha256: String,
    pub reason: String,
    pub created_at: i64,
}

/// 按需下载登记记录
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentPendingDownload {
    pub attachment_id: String,
    pub target_fingerprint: String,
    pub object_key: String,
    pub remote_version: String,
    pub created_at: i64,
}

/// 纯函数：根据有效的 Attachment ID 生成唯一的对象键。
///
/// 格式为 `objects/v1/<attachment_id>`。
/// 必须是有效 UUID 字符串；空值、含路径分隔符、控制字符或非 UUID 返回错误。
pub fn object_key_from_attachment_id(attachment_id: &str) -> Result<String, &'static str> {
    if attachment_id.is_empty()
        || attachment_id.contains('/')
        || attachment_id.contains('\\')
        || attachment_id
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("invalid attachment id");
    }
    let parsed = uuid::Uuid::parse_str(attachment_id).map_err(|_| "invalid attachment id")?;
    let canonical = parsed.to_string();
    if canonical != attachment_id.to_ascii_lowercase() {
        return Err("invalid attachment id");
    }
    Ok(format!("objects/v1/{canonical}"))
}

/// Local metadata observed before downloading or resolving an attachment file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentFileGuard {
    pub attachment_id: String,
    pub version: i64,
    pub file_path: String,
}

/// On-disk recovery record; no automatic destructive replay is permitted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentFileRecovery {
    pub attachment_id: String,
    #[serde(alias = "file_library_id")]
    pub target_fingerprint: String,
    pub target: std::path::PathBuf,
    pub temporary: std::path::PathBuf,
    pub original: std::path::PathBuf,
    pub downloaded: std::path::PathBuf,
    pub remote_version: String,
    pub downloaded_sha256: String,
    pub outcome: String,
}

/// Actionable diagnostics for a file round. No credentials or remote content.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttachmentFileProblemKind {
    Missing,
    InvalidMetadata,
    LocalUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AttachmentFileProblem {
    pub target_fingerprint: String,
    pub kind: AttachmentFileProblemKind,
    pub literature_id: String,
    pub literature_title: String,
    pub attachment_id: String,
    pub file_name: String,
    pub local_path: String,
    pub object_key: String,
}
