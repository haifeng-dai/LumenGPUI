//! Stable errors shared with UI callers; language selection belongs to the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncError {
    Busy,
    DocumentOpen,
    RecoveryRequired,
    Cancelled,
    SetupRequired,
    TargetChanged,
    LocalChanged,
    RemoteChanged,
    Unsupported,
    LocalUnavailable,
    RemoteMissing,
    RemoteRecordMissing,
    ConflictMissing,
    ConflictChanged,
    BackendUnavailable,
    OperationFailed,
    FileSyncIncomplete,
    SetupInterrupted,
}

impl SyncError {
    pub fn from_error(error: &anyhow::Error) -> Self {
        error
            .downcast_ref::<Self>()
            .copied()
            .unwrap_or(Self::OperationFailed)
    }
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SyncError {}

/// 只持久化受控类别，未知错误不保存正文。
pub(crate) fn failure(stage: &str, error: &anyhow::Error) -> models::sync::SyncFailure {
    models::sync::SyncFailure {
        stage: stage.to_owned(),
        category: error_category(error).to_owned(),
    }
}

pub(crate) fn error_category(error: &anyhow::Error) -> &'static str {
    let text = error
        .chain()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    if text.contains("invalid_remote_record") {
        "invalid_remote_record"
    } else if text.contains("401")
        || text.contains("403")
        || text.contains("unauthorized")
        || text.contains("access denied")
        || text.contains("authentication")
    {
        "authentication"
    } else if text.contains("permission denied")
        || text.contains("read-only")
        || text.contains("not read-only")
    {
        "permission"
    } else if text.contains("no space") || text.contains("disk full") {
        "disk_full"
    } else if text.contains("timeout") || text.contains("timed out") {
        "timeout"
    } else if text.contains("connection")
        || text.contains("connect")
        || text.contains("dns")
        || text.contains("network")
    {
        "connection"
    } else if text.contains("schema")
        || text.contains("column")
        || text.contains("table")
        || text.contains("invalidquery")
    {
        "schema"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_classify_failures_without_persisting_error_text() {
        for (message, category) in [
            ("HTTP 401 unauthorized password=secret", "authentication"),
            ("Permission denied token=secret", "permission"),
            ("No space left on device /private/user", "disk_full"),
            ("Connection timed out https://user:secret@host", "timeout"),
            ("connection refused password=secret", "connection"),
            (
                "invalid_remote_record private payload",
                "invalid_remote_record",
            ),
            ("unknown token=secret", "unknown"),
        ] {
            let diagnostic = failure("download", &anyhow::anyhow!(message).context("sync failed"));
            assert_eq!(diagnostic.category, category);
            assert_eq!(diagnostic.stage, "download");
            let json = serde_json::to_string(&diagnostic).unwrap();
            assert!(!json.contains("secret"));
            assert!(!json.contains("private"));
        }
    }
}
