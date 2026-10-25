use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

/// 在下载事务内读取的本地记录状态，供服务层裁决。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalRecordState {
    pub is_dirty: bool,
    pub synced_version: i64,
}

/// 服务层为一条远端记录选择的操作；数据库层只负责原子执行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadAction {
    Apply,
    Skip,
    Conflict,
    VersionRegression,
}

/// 数据库同步支持的实体；SQL 表名只从此枚举取得。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SyncEntityType {
    Literature,
    Publication,
    Author,
    LiteratureAuthor,
    Folder,
    LiteratureFolder,
    Tag,
    LiteratureTag,
    Attachment,
    Feed,
    FeedItem,
    Citation,
    Annotation,
    LiteratureNote,
}

impl SyncEntityType {
    /// 按依赖顺序排列；删除时使用反序。
    pub const ALL: [Self; 14] = [
        Self::Publication,
        Self::Author,
        Self::Folder,
        Self::Tag,
        Self::Feed,
        Self::Literature,
        Self::FeedItem,
        Self::Attachment,
        Self::Annotation,
        Self::LiteratureNote,
        Self::Citation,
        Self::LiteratureAuthor,
        Self::LiteratureFolder,
        Self::LiteratureTag,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Literature => "literatures",
            Self::Publication => "publications",
            Self::Author => "authors",
            Self::LiteratureAuthor => "literature_authors",
            Self::Folder => "folders",
            Self::LiteratureFolder => "literature_folders",
            Self::Tag => "tags",
            Self::LiteratureTag => "literature_tags",
            Self::Attachment => "attachments",
            Self::Feed => "feeds",
            Self::FeedItem => "feed_items",
            Self::Citation => "literature_citations",
            Self::Annotation => "annotations",
            Self::LiteratureNote => "literature_notes",
        }
    }

    pub const fn key_columns(self) -> &'static [&'static str] {
        match self {
            Self::LiteratureAuthor => &["literature_id", "author_id"],
            Self::LiteratureFolder => &["literature_id", "folder_id"],
            Self::LiteratureTag => &["literature_id", "tag_id"],
            Self::Citation => &["source_id", "target_id"],
            _ => &["id"],
        }
    }
}

/// 当前设备已确认的数据库目标和待确认状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalSyncState {
    pub target: Option<String>,
    pub setup_pending: bool,
}

/// 首个失败的脱敏诊断；类别和阶段为稳定标识，不保存错误正文或凭据。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncFailure {
    pub stage: String,
    pub category: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseSyncSummary {
    #[serde(default)]
    pub run_id: String,
    #[serde(default)]
    pub failure: Option<SyncFailure>,
    pub uploaded: usize,
    #[serde(default)]
    pub superseded: usize,
    pub downloaded: usize,
    pub conflicts: usize,
    pub failures: usize,
    /// A complete inventory or selected fetch could not find a previously observed record.
    #[serde(default)]
    pub remote_missing: bool,
    /// DB-004: remote.version < synced_version observations this run.
    #[serde(default)]
    pub version_regressions: usize,
    pub complete: bool,
    pub updated_at: i64,
    #[serde(default, alias = "identity_error")]
    pub setup_error: Option<String>,
}

/// 持久化的整条记录冲突。记录内容在数据库层保持 JSON 文本，业务层负责反序列化和裁决。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncConflict {
    pub entity_type: String,
    pub entity_id: String,
    pub local_record: String,
    pub remote_record: String,
    pub remote_version: i64,
    pub detected_at: i64,
}

/// 用户看到的冲突及当时本地完整记录；None 表示本地记录缺失。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncConflictConfirmation {
    pub conflict: SyncConflict,
    pub local_record: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum SyncEntityKey {
    Id(String),
    Relation { left: String, right: String },
}

/// Canonical persisted key. Relation IDs are length-prefixed UTF-8 values.
pub fn canonical_key(key: &SyncEntityKey) -> String {
    match key {
        SyncEntityKey::Id(id) => id.clone(),
        SyncEntityKey::Relation { left, right } => {
            format!("r1:{}:{}{}:{}", left.len(), left, right.len(), right)
        }
    }
}
pub fn decode_relation_key(value: &str) -> std::result::Result<(String, String), String> {
    let rest = value
        .strip_prefix("r1:")
        .ok_or_else(|| "unsupported relation key version".to_string())?;
    let (left_len, rest) = rest
        .split_once(':')
        .ok_or_else(|| "missing relation key length".to_string())?;
    let left_len = left_len
        .parse::<usize>()
        .map_err(|_| "invalid relation key length".to_string())?;
    if rest.len() < left_len || !rest.is_char_boundary(left_len) {
        return Err("truncated relation key".to_string());
    }
    let left = &rest[..left_len];
    let rest = &rest[left_len..];
    let (right_len, right) = rest
        .split_once(':')
        .ok_or_else(|| "missing relation key value".to_string())?;
    let right_len = right_len
        .parse::<usize>()
        .map_err(|_| "invalid relation key length".to_string())?;
    if right.len() != right_len || !right.is_char_boundary(right_len) {
        return Err("invalid relation key byte length".to_string());
    }
    Ok((left.to_string(), right.to_string()))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteRecord {
    pub entity_type: SyncEntityType,
    pub version: i64,
    pub payload: JsonValue,
}

/// Remote inventory entry; includes live records and tombstones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncRecordVersion {
    pub entity_type: SyncEntityType,
    pub key: SyncEntityKey,
    pub version: i64,
}

/// Local confirmed baseline, read without loading full business payloads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSyncEntry {
    pub entity_type: SyncEntityType,
    pub key: SyncEntityKey,
    pub synced_version: i64,
}

impl RemoteRecord {
    pub fn key(&self) -> Option<SyncEntityKey> {
        let entity = self.entity_type;
        let object = self.payload.as_object()?;
        let keys = entity.key_columns();
        if keys.len() == 1 {
            Some(SyncEntityKey::Id(
                object.get(keys[0])?.as_str()?.to_string(),
            ))
        } else {
            Some(SyncEntityKey::Relation {
                left: object.get(keys[0])?.as_str()?.to_string(),
                right: object.get(keys[1])?.as_str()?.to_string(),
            })
        }
    }

    pub fn canonical_key(&self) -> Option<String> {
        Some(canonical_key(&self.key()?))
    }
}

/// 原子下载批处理结果。服务层裁决，数据库在事务中执行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadApplyOutcome {
    pub applied: usize,
    pub conflicts: usize,
    pub skipped: usize,
    /// 服务层检测到的远端版本回退数量。
    pub version_regressions: usize,
}

/// Device-local attachment columns; never adopted from another device.
pub const ATTACHMENT_LOCAL_FIELDS: [&str; 3] = ["file_path", "etag", "hash"];
