use anyhow::{Result, anyhow};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

/// 校验字符串是否为规范小写 UUID
pub fn validate_canonical_uuid(s: &str, field_name: &str) -> anyhow::Result<()> {
    if s.is_empty()
        || s.contains('/')
        || s.contains('\\')
        || s.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(anyhow::anyhow!(
            "invalid {field_name}: contains whitespace, control or path characters"
        ));
    }
    let parsed = uuid::Uuid::parse_str(s)
        .map_err(|_| anyhow::anyhow!("{field_name} is not a valid UUID: {s}"))?;
    if parsed.to_string() != s {
        return Err(anyhow::anyhow!(
            "{field_name} is not in canonical lowercase UUID format: {s}"
        ));
    }
    Ok(())
}

/// 远端对象条目
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteObjectEntry {
    pub object_key: String,
    pub remote_version: String,
}

/// 对象上传结果（区分新创建与已存在）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadObjectResult {
    /// 成功创建新对象，携带远端版本（ETag 或 Drive modifiedTime/id）
    Created(String),
    /// 远端对象已存在（create-only 保护生效）
    AlreadyExists,
}

/// FILE-001: CAS 条件更新结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateObjectResult {
    /// 远端已接受更新，携带新的远端版本
    Updated(String),
    /// expected_remote_version 与当前远端不一致（412 / 等价语义）
    VersionConflict,
    /// 后端无法安全条件更新；禁止先查后写
    Unsupported,
}

/// FILE-003: CAS 条件删除结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteObjectResult {
    /// 条件删除成功
    Deleted,
    /// 对象已不存在（身份/清单已确认前提下的 404）
    AlreadyAbsent,
    /// expected_remote_version 与当前远端不一致（412）
    VersionConflict,
    /// 后端无法安全条件删除
    Unsupported,
}

/// 严格校验对象键是否为规范的 objects/v1/<canonical UUID>
pub fn validate_canonical_object_key(object_key: &str) -> Result<String> {
    let prefix = "objects/v1/";
    if !object_key.starts_with(prefix) {
        return Err(anyhow!("对象键 '{object_key}' 缺少规范前缀 '{prefix}'"));
    }
    let leaf = &object_key[prefix.len()..];
    validate_canonical_uuid(leaf, "object key UUID")?;
    Ok(leaf.to_string())
}

/// 附件同步后端接口（新协议）
///
/// 每个实现（WebDAV、SFTP、Google Drive 等）
/// 负责将协议细节封闭在文件内部。
pub trait AttachmentBackend: Send + Sync {
    /// 后端名称标识，如 "webdav"、"google_drive"
    fn name(&self) -> &str;

    /// 是否已启用
    fn is_enabled(&self) -> bool;

    /// 测试连接是否可用
    fn test_connection(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Create/verify object directories only after an explicit target confirmation.
    fn prepare_target(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
        Box::pin(async { anyhow::bail!("Unsupported target preparation") })
    }

    /// Read-only compatibility fingerprint for importing local legacy records.
    fn legacy_configuration_fingerprint(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send>> {
        let fingerprint = self.configuration_fingerprint();
        Box::pin(async move { fingerprint.await.map(Some) })
    }

    /// 列出所有对象
    fn list_objects(&self) -> Pin<Box<dyn Future<Output = Result<Vec<RemoteObjectEntry>>> + Send>>;

    /// 条件上传对象（仅当对象不存在时创建，绝不覆盖）
    fn upload_object_if_absent(
        &self,
        object_key: String,
        local_path: PathBuf,
    ) -> Pin<Box<dyn Future<Output = Result<UploadObjectResult>> + Send>>;

    /// 仅用于用户确认“使用本地”的 WebDAV 切换；普通同步仍使用条件写入。
    fn overwrite_object(
        &self,
        object_key: String,
        local_path: PathBuf,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
        let _ = (object_key, local_path);
        Box::pin(async { anyhow::bail!("当前后端不支持显式覆盖上传") })
    }

    /// FILE-001: 条件更新已存在对象（CAS）。
    ///
    /// 输入当前观察到的 `expected_remote_version`；仅当远端仍为该版本时写入。
    /// 不支持安全条件更新的后端必须返回 `Unsupported`，禁止先查后写。
    fn update_object_if_version(
        &self,
        object_key: String,
        local_path: PathBuf,
        expected_remote_version: String,
    ) -> Pin<Box<dyn Future<Output = Result<UpdateObjectResult>> + Send>>;

    /// 下载对象到临时文件路径（404 返回 None，成功返回远端版本）
    fn download_object(
        &self,
        object_key: String,
        temporary_path: PathBuf,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send>>;

    /// FILE-003: 条件删除对象。
    ///
    /// 仅当远端版本仍等于 `expected_remote_version` 时删除。
    /// 404 在清单已确认前提下返回 `AlreadyAbsent`；412 → `VersionConflict`。
    fn delete_object(
        &self,
        object_key: String,
        expected_remote_version: String,
    ) -> Pin<Box<dyn Future<Output = Result<DeleteObjectResult>> + Send>>;

    /// 返回该 backend 实例的不可逆配置指纹（SHA-256 十六进制字符串）。
    ///
    /// 规则：
    /// - 输入为规范化非秘密标识：backend 种类 + endpoint/path/账户稳定标识；
    /// - 密码、access token、refresh token、client secret 永不参与摘要；
    /// - 相同规范化配置必须输出相同指纹；
    /// - endpoint/path/账户变化必须改变指纹。
    fn configuration_fingerprint(&self) -> Pin<Box<dyn Future<Output = Result<String>> + Send>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_canonical_object_key_validations() {
        // Valid
        let valid_key = "objects/v1/550e8400-e29b-41d4-a716-446655440000";
        assert_eq!(
            validate_canonical_object_key(valid_key).unwrap(),
            "550e8400-e29b-41d4-a716-446655440000"
        );

        // Missing prefix
        assert!(validate_canonical_object_key("550e8400-e29b-41d4-a716-446655440000").is_err());
        assert!(
            validate_canonical_object_key("objects/v2/550e8400-e29b-41d4-a716-446655440000")
                .is_err()
        );

        // Display name or non-UUID
        assert!(validate_canonical_object_key("objects/v1/paper.pdf").is_err());
        assert!(validate_canonical_object_key("objects/v1/../secret.txt").is_err());
        assert!(
            validate_canonical_object_key("objects/v1/550E8400-E29B-41D4-A716-446655440000")
                .is_err()
        );
    }
}
