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
    BackendUnavailable,
    OperationFailed,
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
