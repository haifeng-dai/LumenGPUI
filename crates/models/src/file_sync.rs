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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSyncSummary {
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
    /// services 编码的脱敏状态类别（如 `complete` / `partial_failure` / `error`）
    pub state: String,
    /// services 编码的脱敏原因类别；成功轮次为 `None`
    pub reason: Option<String>,
    /// 本轮 run_id（与总轮次日志共用）
    pub run_id: String,
    /// 本轮所属文件库；身份未知时为 `None`
    pub file_library_id: Option<String>,
    pub updated_at: i64,
}

/// 附件确认状态快照，供 services 逐项裁决上传/删除门槛。
///
/// 由一次查询批量返回，禁止 N+1。database 不做确认裁决。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentSyncSnapshot {
    pub id: String,
    pub version: i64,
    pub synced_version: i64,
    pub is_dirty: bool,
    pub is_deleted: bool,
    pub file_path: String,
    pub file_name: String,
}

/// 文件资料库绑定信息
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLibraryBinding {
    pub file_library_id: String,
    pub backend_kind: String,
    pub backend_fingerprint: String,
    pub protocol_version: u32,
    pub confirmed_at: i64,
}

/// 附件在特定文件资料库下的基准线状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentFileBaseline {
    pub attachment_id: String,
    pub file_library_id: String,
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
    pub file_library_id: String,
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
    pub file_library_id: String,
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
