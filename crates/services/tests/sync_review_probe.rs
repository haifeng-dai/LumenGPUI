use database::state::LocalStateManager;
use models::file_sync::{AttachmentFileRecovery, FileSyncSummary};
use services::app::MainApp;
use std::{path::PathBuf, sync::Arc};

fn setup() -> (PathBuf, MainApp) {
    let root = std::env::temp_dir().join(format!("lumen-sync-review-{}", uuid::Uuid::new_v4()));
    let mut config = services::config::default_app_config();
    config.base_dir = root.join("config");
    config.attachment_path = root.join("attachments");
    config.database.use_remote = false;
    config.webdav.enabled = false;
    config.google_drive.enabled = false;
    let state = Arc::new(LocalStateManager::new(config.base_dir.clone()));
    state.init().unwrap();
    (
        root,
        MainApp::new(config, state, models::AppUiState::default()).0,
    )
}

#[test]
fn inactive_and_unmapped_legacy_corruption_remain_visible() {
    let (root, app) = setup();
    app.db
        .set_sync_meta("active_file_target", "active-target")
        .unwrap();
    for target in ["inactive-target", "b1a721cc-409c-4e7a-ae2e-3538313743da"] {
        let mut summary: FileSyncSummary = serde_json::from_value(serde_json::json!({
            "uploaded":0,"downloaded":0,"deleted":0,"skipped":0,"waiting":0,
            "pending_download":0,"unrecoverable_missing":0,"conflicts":0,
            "unknown_divergence":0,"failures":0,"state":"invalid-state",
            "reason":null,"run_id":"test","target_fingerprint":target,"updated_at":0
        }))
        .unwrap();
        app.db.set_file_sync_summary(&summary).unwrap();
        assert!(app.sync_service.file_sync_summary().is_err(), "{target}");
        summary.state = "complete".into();
        app.db.set_file_sync_summary(&summary).unwrap();
        assert!(
            app.sync_service.file_sync_summary().unwrap().is_none(),
            "{target}"
        );
    }
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn unknown_recovery_outcome_produces_safe_recovery_conflict() {
    let (root, app) = setup();
    let directory = root.join("isolated-recovery");
    std::fs::create_dir_all(&directory).unwrap();
    let target = directory.join("target.pdf");
    std::fs::write(&target, b"isolated file").unwrap();
    let attachment_id = uuid::Uuid::new_v4().to_string();
    let record = AttachmentFileRecovery {
        attachment_id: attachment_id.clone(),
        target_fingerprint: "target-a".into(),
        target,
        temporary: directory.join("temporary"),
        original: directory.join("original"),
        downloaded: directory.join("downloaded"),
        remote_version: "v1".into(),
        downloaded_sha256: "hash".into(),
        outcome: "future-unknown-state".into(),
    };
    std::fs::write(
        directory.join("recovery.json"),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    app.db
        .set_sync_meta(
            "attachment_file_recovery_index",
            &serde_json::to_string(&[&directory]).unwrap(),
        )
        .unwrap();
    app.sync_service
        .restore_file_status_from_persistent_conflicts()
        .unwrap();
    let conflicts = app
        .db
        .get_attachment_file_conflicts(&attachment_id, "target-a")
        .unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].reason, "recovery_required");
    assert!(record.target.is_file());
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}
