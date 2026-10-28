//! Download landing: fixed expectations, retained originals, conditional local confirmation.
use super::{SyncError, attachments::compute_file_hash, diagnostics::error_message};
use anyhow::{Result, anyhow};
use database::Database;
use models::file_sync::{AttachmentFileConflict, AttachmentFileGuard, AttachmentFileRecovery};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const INDEX: &str = "attachment_file_recovery_index";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LandOutcome {
    Replaced,
    AdoptedExisting,
    VersionMismatch,
    Conflict,
    UnknownDivergence,
    Deferred,
    Failed,
    BaselineWriteFailed,
}

pub(crate) struct LandingRequest {
    pub attachment_id: String,
    pub target_fingerprint: String,
    pub object_key: String,
    pub temporary: PathBuf,
    pub target: PathBuf,
    pub observed_version: String,
    pub downloaded_version: String,
    pub expected_hash: Option<String>,
    pub expected: AttachmentFileGuard,
    pub compare_only: bool,
    pub user_confirmed: bool,
}

fn index(db: &Database) -> Result<Vec<PathBuf>> {
    db.get_sync_meta(INDEX)?
        .map(|value| serde_json::from_str(&value).map_err(Into::into))
        .unwrap_or_else(|| Ok(Vec::new()))
}

fn write_record(directory: &Path, record: &AttachmentFileRecovery) -> Result<()> {
    let temporary = directory.join(format!("record-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(record)?)?;
    file.sync_all()?;
    // Only the application's own descriptor is replaced, never a user's document.
    fs::rename(temporary, directory.join("recovery.json"))?;
    Ok(())
}

fn read_record(db: &Database, directory: &Path) -> Result<AttachmentFileRecovery> {
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(directory.join("recovery.json"))?)?;
    let legacy = value
        .get("file_library_id")
        .and_then(|id| id.as_str())
        .map(str::to_owned);
    let mut record: AttachmentFileRecovery = serde_json::from_value(value)?;
    if let Some(legacy_id) = legacy {
        record.target_fingerprint = db
            .legacy_file_target(&legacy_id)?
            .unwrap_or_else(|| format!("legacy:{legacy_id}"));
    } else if let Some(legacy_id) = record.target_fingerprint.strip_prefix("legacy:")
        && let Some(target) = db.legacy_file_target(legacy_id)?
    {
        record.target_fingerprint = target;
    }
    Ok(record)
}

pub(crate) fn retained_directories(db: &Database, attachment_id: &str) -> Result<Vec<PathBuf>> {
    index(db)?
        .into_iter()
        .filter_map(|directory| match read_record(db, &directory) {
            Ok(record) if record.attachment_id == attachment_id => Some(Ok(directory)),
            Ok(_) => None,
            Err(error) => Some(Err(error)),
        })
        .collect()
}

pub(crate) fn restore_known_pending(db: &Database) -> Result<()> {
    let mut targets = std::collections::HashSet::new();
    for directory in index(db)? {
        targets.insert(read_record(db, &directory)?.target_fingerprint);
    }
    for target in targets {
        restore_pending(db, &target)?;
    }
    Ok(())
}

pub(crate) fn restore_pending(db: &Database, target: &str) -> Result<()> {
    for directory in index(db)? {
        let mut record = read_record(db, &directory)?;
        if record.target_fingerprint != target {
            continue;
        }
        match record.outcome.as_str() {
            "committed" | "retained" => continue,
            "document_open"
                if match fs::symlink_metadata(&record.original) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                    Err(error) => return Err(error.into()),
                    Ok(_) => false,
                } =>
            {
                if crate::pdf::document_is_open(&record.target)? {
                    continue;
                }
                // The original was never touched. Keep the downloaded copy and retry normally.
                record.outcome = "retained".into();
                write_record(&directory, &record)?;
                continue;
            }
            _ => {}
        }
        let reason = match record.outcome.as_str() {
            "file_conflict" | "annotation_confirmation" => "file_conflict",
            "unknown_divergence" | "target_not_regular" => "unknown_divergence",
            _ => "recovery_required",
        };
        if db
            .get_attachment_file_conflicts(&record.attachment_id, target)?
            .iter()
            .any(|conflict| conflict.reason == reason)
        {
            continue;
        }
        let hash = match fs::symlink_metadata(&record.target) {
            Ok(metadata) if metadata.is_file() => compute_file_hash(&record.target)?,
            Ok(_) => String::new(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error.into()),
        };
        db.upsert_file_conflict(&AttachmentFileConflict {
            attachment_id: record.attachment_id.clone(),
            target_fingerprint: target.into(),
            object_key: models::file_sync::object_key_from_attachment_id(&record.attachment_id)
                .map_err(|error| anyhow!(error))?,
            remote_version: record.remote_version,
            local_sha256: hash,
            reason: reason.into(),
            created_at: chrono::Utc::now().timestamp(),
        })?;
    }
    Ok(())
}

pub(crate) fn acknowledge_retained(db: &Database, attachment_id: &str, target: &str) -> Result<()> {
    for directory in retained_directories(db, attachment_id)? {
        let mut record = read_record(db, &directory)?;
        if record.target_fingerprint == target && record.outcome != "committed" {
            record.outcome = "retained".into();
            write_record(&directory, &record)?;
        }
    }
    Ok(())
}

fn metadata_matches(db: &Database, expected: &AttachmentFileGuard) -> Result<bool> {
    Ok(db
        .attachment_sync_snapshot(&expected.attachment_id)?
        .is_some_and(|current| {
            !current.is_deleted
                && current.literature_deleted == Some(false)
                && current.version == expected.version
                && current.file_path == expected.file_path
        }))
}

fn record_conflict(
    db: &Database,
    request: &LandingRequest,
    hash: String,
    reason: &str,
) -> Result<()> {
    db.upsert_file_conflict(&AttachmentFileConflict {
        attachment_id: request.attachment_id.clone(),
        target_fingerprint: request.target_fingerprint.clone(),
        object_key: request.object_key.clone(),
        remote_version: request.downloaded_version.clone(),
        local_sha256: hash,
        reason: reason.into(),
        created_at: chrono::Utc::now().timestamp(),
    })?;
    Ok(())
}

pub(crate) fn land(db: &Database, request: LandingRequest) -> Result<LandOutcome> {
    if request.downloaded_version.is_empty()
        || request.downloaded_version != request.observed_version
    {
        fs::remove_file(&request.temporary)?;
        return Ok(LandOutcome::VersionMismatch);
    }
    let downloaded_hash = compute_file_hash(&request.temporary)?;
    let parent = request
        .target
        .parent()
        .ok_or_else(|| anyhow!(SyncError::LocalUnavailable))?;
    let directory = parent.join(format!(".lumen-recovery-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&directory)?;
    let mut record = AttachmentFileRecovery {
        attachment_id: request.attachment_id.clone(),
        target_fingerprint: request.target_fingerprint.clone(),
        target: request.target.clone(),
        temporary: request.temporary.clone(),
        original: directory.join(
            request
                .target
                .extension()
                .map(|extension| format!("original.{}", extension.to_string_lossy()))
                .unwrap_or_else(|| "original".into()),
        ),
        downloaded: directory.join(
            request
                .target
                .extension()
                .map(|extension| format!("downloaded.{}", extension.to_string_lossy()))
                .unwrap_or_else(|| "downloaded".into()),
        ),
        remote_version: request.downloaded_version.clone(),
        downloaded_sha256: downloaded_hash.clone(),
        outcome: "prepared".into(),
    };
    write_record(&directory, &record)?;
    let mut directories = index(db)?;
    directories.push(directory.clone());
    db.set_sync_meta(INDEX, &serde_json::to_string(&directories)?)?;
    file::landing::move_without_overwrite(&request.temporary, &record.downloaded)?;
    fs::File::open(&record.downloaded)?.sync_all()?;

    // The PDF worker takes this same lock while opening and closing physical documents.
    let readers = crate::pdf::OPEN_PDF_PATHS
        .lock()
        .map_err(|_| anyhow!(SyncError::DocumentOpen))?;
    let key = crate::pdf::pdf_path_key(&request.target)?;
    if readers.values().any(|path| path == &key) {
        record.outcome = "document_open".into();
        write_record(&directory, &record)?;
        return Ok(LandOutcome::Deferred);
    }
    if !metadata_matches(db, &request.expected)? {
        record.outcome = "metadata_changed".into();
        write_record(&directory, &record)?;
        record_conflict(db, &request, String::new(), "recovery_required")?;
        return Ok(LandOutcome::Conflict);
    }

    let current_hash = match fs::symlink_metadata(&request.target) {
        Ok(metadata) if metadata.is_file() => Some(compute_file_hash(&request.target)?),
        Ok(_) => {
            record.outcome = "target_not_regular".into();
            write_record(&directory, &record)?;
            record_conflict(db, &request, String::new(), "unknown_divergence")?;
            return Ok(LandOutcome::UnknownDivergence);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    if current_hash.as_deref() == Some(downloaded_hash.as_str()) {
        super::attachments::commit_attachment_success(
            db,
            &request.target_fingerprint,
            &request.object_key,
            &request.downloaded_version,
            &downloaded_hash,
            &request.target.to_string_lossy(),
            &request.expected,
            false,
        )?;
        record.outcome = "committed".into();
        write_record(&directory, &record)?;
        return Ok(LandOutcome::AdoptedExisting);
    }
    if current_hash.is_none() && request.expected_hash.is_some() {
        record.outcome = "local_disappeared".into();
        write_record(&directory, &record)?;
        record_conflict(db, &request, String::new(), "recovery_required")?;
        return Ok(LandOutcome::Conflict);
    }
    if let Some(hash) = current_hash.as_ref()
        && !request.user_confirmed
    {
        let attachment = db
            .get_attachment(&request.attachment_id)?
            .ok_or_else(|| anyhow!(SyncError::LocalChanged))?;
        let document_id = format!("{}::{}", attachment.literature_id, attachment.id);
        if !db.load_annotations(&document_id)?.is_empty() {
            record.outcome = "annotation_confirmation".into();
            write_record(&directory, &record)?;
            record_conflict(db, &request, hash.clone(), "file_conflict")?;
            return Ok(LandOutcome::Conflict);
        }
    }
    if let Some(hash) = current_hash {
        if request.compare_only || request.expected_hash.as_deref() != Some(hash.as_str()) {
            let reason = if !request.compare_only && request.expected_hash.is_some() {
                "file_conflict"
            } else {
                "unknown_divergence"
            };
            record.outcome = reason.into();
            write_record(&directory, &record)?;
            record_conflict(db, &request, hash, reason)?;
            return Ok(
                if !request.compare_only && request.expected_hash.is_some() {
                    LandOutcome::Conflict
                } else {
                    LandOutcome::UnknownDivergence
                },
            );
        }
        // Preserve the actual inode that occupied the path, then verify it again.
        file::landing::move_without_overwrite(&request.target, &record.original)?;
        record.outcome = "original_preserved".into();
        write_record(&directory, &record)?;
        if !fs::symlink_metadata(&record.original)?.is_file()
            || compute_file_hash(&record.original)? != hash
            || !metadata_matches(db, &request.expected)?
        {
            // Restore only if no new target has appeared. Never overwrite during rollback.
            if let Err(error) =
                file::landing::move_without_overwrite(&record.original, &request.target)
            {
                log::warn!(
                    "[Sync][stage=landing] attachment_id={} original={} error={}",
                    request.attachment_id,
                    error_message(record.original.display()),
                    error_message(&error)
                );
            }
            record.outcome = "recovery_required".into();
            write_record(&directory, &record)?;
            record_conflict(db, &request, hash, "recovery_required")?;
            return Ok(LandOutcome::Conflict);
        }
    }
    if let Err(error) = file::landing::move_without_overwrite(&record.downloaded, &request.target) {
        record.outcome = "install_blocked".into();
        write_record(&directory, &record)?;
        record_conflict(db, &request, String::new(), "recovery_required")?;
        log::warn!(
            "[Sync][stage=landing] attachment_id={} retained={} error={}",
            request.attachment_id,
            error_message(directory.display()),
            error_message(&error)
        );
        return Ok(LandOutcome::Conflict);
    }
    record.outcome = "installed".into();
    write_record(&directory, &record)?;
    if let Some(expected) = request.expected_hash.as_ref()
        && compute_file_hash(&record.original)? != *expected
    {
        record_conflict(db, &request, String::new(), "recovery_required")?;
        return Ok(LandOutcome::Conflict);
    }
    if let Err(error) = super::attachments::commit_attachment_success(
        db,
        &request.target_fingerprint,
        &request.object_key,
        &request.downloaded_version,
        &downloaded_hash,
        &request.target.to_string_lossy(),
        &request.expected,
        false,
    ) {
        if error.downcast_ref::<SyncError>() == Some(&SyncError::LocalChanged) {
            record_conflict(db, &request, String::new(), "recovery_required")?;
            return Ok(LandOutcome::Conflict);
        }
        log::error!(
            "[Sync][stage=landing] operation=confirm_metadata attachment_id={} recovery={} error={}",
            request.attachment_id,
            error_message(directory.display()),
            error_message(&error)
        );
        return Ok(LandOutcome::BaselineWriteFailed);
    }
    record.outcome = "committed".into();
    write_record(&directory, &record)?;
    Ok(LandOutcome::Replaced)
}
