use crate::ui::views::main_window::MainWindow;
use gpui::{Entity, WeakEntity, Window, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, Disableable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, Language, t};
use services::{
    app::MainApp,
    sync::{DatabaseSyncStatus, FileSyncStatus, FileSyncSummaryView},
};
use std::sync::Arc;

pub(crate) fn review_database_conflicts(status: &DatabaseSyncStatus, count: usize) -> bool {
    count > 0
        && !matches!(
            status,
            DatabaseSyncStatus::NeedsSetup | DatabaseSyncStatus::Syncing
        )
}

pub(crate) fn status_text(
    db: &DatabaseSyncStatus,
    file: &FileSyncStatus,
    db_enabled: bool,
    lang: Language,
) -> (String, String) {
    let database = if !db_enabled {
        I18nKey::SyncDisabled
    } else {
        match db {
            DatabaseSyncStatus::Idle => I18nKey::SyncReady,
            DatabaseSyncStatus::Syncing => I18nKey::SyncRunning,
            DatabaseSyncStatus::NeedsSetup => I18nKey::DatabaseSyncNeedsSetup,
            DatabaseSyncStatus::Conflict => I18nKey::DatabaseSyncConflict,
            DatabaseSyncStatus::PartialFailure => I18nKey::DatabaseSyncPartialFailure,
            DatabaseSyncStatus::PendingLocalChanges => I18nKey::DatabaseSyncPendingLocalChanges,
            DatabaseSyncStatus::RemoteVersionRegression => {
                I18nKey::DatabaseSyncRemoteVersionRegression
            }
            DatabaseSyncStatus::Error(_) => I18nKey::DatabaseSyncError,
        }
    };
    if let FileSyncStatus::Error(kind) = file {
        return (
            t(database, lang).to_string(),
            file_error_text(*kind, lang).to_string(),
        );
    }
    let attachments = match file {
        FileSyncStatus::Disabled => I18nKey::SyncDisabled,
        FileSyncStatus::Idle | FileSyncStatus::Complete => I18nKey::SyncReady,
        FileSyncStatus::Syncing => I18nKey::SyncRunning,
        FileSyncStatus::NeedsRecheck => I18nKey::SyncRecheckRequired,
        FileSyncStatus::InitializationRequired => I18nKey::SyncSetupRequired,
        FileSyncStatus::Waiting => I18nKey::FileSyncWaitingStatus,
        FileSyncStatus::Error(_)
        | FileSyncStatus::NeedsAttention
        | FileSyncStatus::PartialFailure => I18nKey::FileSyncNeedsAttention,
    };
    (
        t(database, lang).to_string(),
        t(attachments, lang).to_string(),
    )
}

pub(crate) struct SyncStatusDialog {
    app: Arc<MainApp>,
    owner: WeakEntity<MainWindow>,
}

impl SyncStatusDialog {
    pub(crate) fn new(
        app: Arc<MainApp>,
        owner: Entity<MainWindow>,
        cx: &mut Context<Self>,
    ) -> Self {
        // MainWindow already receives the services refresh bridge; observe it instead of polling.
        cx.observe(&owner, |_, _, cx| cx.notify()).detach();
        Self {
            app,
            owner: owner.downgrade(),
        }
    }
}

impl Render for SyncStatusDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.app.sync_state.lock().unwrap().clone();
        let config = self.app.config.lock().unwrap().clone();
        let lang = self.app.current_language();
        let (database, attachments) = status_text(
            &state.database_sync_status,
            &state.file_sync_status,
            config.database.use_remote,
            lang,
        );
        let summary = match self.app.file_sync_summary() {
            Ok(Some(summary)) => format_file_sync_summary(&summary, lang),
            Ok(None) => String::new(),
            Err(_) => t(I18nKey::FileSyncSummaryUnavailable, lang).to_string(),
        };
        let database_failure = match self.app.database_sync_summary() {
            Ok(Some(summary)) => summary
                .failure
                .as_ref()
                .map(|failure| format_sync_failure(failure, &summary.run_id, lang)),
            Ok(None) => None,
            Err(_) => Some(t(I18nKey::SyncStateReadFailed, lang).to_owned()),
        };
        let mut cards = v_flex()
            .id("sync-status-details")
            .w_full()
            .max_h(px(480.))
            .overflow_y_scroll()
            .gap_3();
        for files in [false, true] {
            let owner = self.owner.clone();
            let app = self.app.clone();
            let enabled = if files {
                config.webdav.enabled || config.google_drive.enabled
            } else {
                config.database.use_remote
            };
            let configuring = self.app.sync_service.configuration_pending_for(files);
            let queued = if files {
                state.file_queued
            } else {
                state.database_queued
            };
            let running = if files {
                matches!(state.file_sync_status, FileSyncStatus::Syncing)
            } else {
                matches!(state.database_sync_status, DatabaseSyncStatus::Syncing)
            };
            let setup = if files {
                matches!(
                    state.file_sync_status,
                    FileSyncStatus::InitializationRequired
                )
            } else {
                matches!(state.database_sync_status, DatabaseSyncStatus::NeedsSetup)
            };
            let conflict = if files {
                self.app.sync_composite_flags().file_conflict_count > 0
            } else {
                review_database_conflicts(
                    &state.database_sync_status,
                    self.app.sync_composite_flags().database_conflict_count,
                )
            };
            let text = if configuring && !running {
                t(I18nKey::SyncTargetSwitchInProgress, lang).to_string()
            } else if queued {
                t(I18nKey::SyncQueued, lang).to_string()
            } else if files {
                attachments.clone()
            } else {
                database.clone()
            };
            let action = if queued {
                I18nKey::SyncCancelWaiting
            } else if !enabled {
                I18nKey::Settings
            } else if setup {
                I18nKey::SyncChooseDirection
            } else if conflict
                || (!files
                    && matches!(
                        state.database_sync_status,
                        DatabaseSyncStatus::PartialFailure
                            | DatabaseSyncStatus::PendingLocalChanges
                            | DatabaseSyncStatus::RemoteVersionRegression
                    ))
            {
                I18nKey::SyncDetails
            } else {
                I18nKey::Sync
            };
            let db = state.database_sync_status.clone();
            cards = cards.child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .bg(cx.theme().muted)
                    .child(div().text_sm().child(t(
                        if files {
                            I18nKey::Attachments
                        } else {
                            I18nKey::SyncMetadataTab
                        },
                        lang,
                    )))
                    .child(div().text_sm().child(text))
                    .when(!files && !running, |card| {
                        if let Some(failure) = &database_failure {
                            card.child(div().text_xs().child(failure.clone()))
                        } else {
                            card
                        }
                    })
                    .when(files && !summary.is_empty(), |card| {
                        card.child(div().text_xs().child(summary.clone()))
                    })
                    .child(
                        Button::new(if files {
                            "sync-file-action"
                        } else {
                            "sync-database-action"
                        })
                        .label(t(action, lang))
                        .disabled(configuring || (running && !queued))
                        .on_click(move |_, window, cx| {
                            if queued {
                                app.sync_service.cancel_waiting(files);
                                return;
                            }
                            window.close_dialog(cx);
                            if let Some(owner) = owner.upgrade() {
                                owner.update(cx, |main, cx| {
                                    if !enabled {
                                        main.open_settings_modal(
                                            cx,
                                            Some(crate::ui::views::settings::SettingsTab::Sync),
                                        );
                                    } else if files {
                                        main.open_file_sync_action(window, cx);
                                    } else {
                                        main.open_database_sync_action(db.clone(), window, cx);
                                    }
                                });
                            }
                        }),
                    ),
            );
        }
        let owner = self.owner.clone();
        cards.child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("sync-settings")
                        .label(t(I18nKey::Settings, lang))
                        .ghost()
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            if let Some(owner) = owner.upgrade() {
                                owner.update(cx, |main, cx| {
                                    main.open_settings_modal(
                                        cx,
                                        Some(crate::ui::views::settings::SettingsTab::Sync),
                                    )
                                });
                            }
                        }),
                )
                .child(
                    Button::new("sync-close")
                        .label(t(I18nKey::Close, lang))
                        .ghost()
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
        )
    }
}

/// Format actionable local file diagnostics without credentials.
pub(crate) fn format_attachment_file_problem(
    problem: &models::file_sync::AttachmentFileProblem,
    run: &str,
    target: &str,
    lang: i18n::Language,
) -> String {
    use models::file_sync::AttachmentFileProblemKind;
    let reason = match problem.kind {
        AttachmentFileProblemKind::Missing => I18nKey::SyncFileMissing,
        AttachmentFileProblemKind::InvalidMetadata => I18nKey::SyncFileInvalidMetadata,
        AttachmentFileProblemKind::LocalUnavailable => I18nKey::SyncFileUnavailable,
    };
    format!(
        "{}\n{}: {} [{}]\n{}: {} [{}]\n{}: {}\n{}: {}\n{}: {}\n{}: {}",
        t(reason, lang),
        t(I18nKey::SyncLiteratureLabel, lang),
        problem.literature_title,
        problem.literature_id,
        t(I18nKey::SyncAttachmentLabel, lang),
        problem.file_name,
        problem.attachment_id,
        t(I18nKey::SyncLocalPathLabel, lang),
        problem.local_path,
        t(I18nKey::SyncRemoteTargetLabel, lang),
        target,
        t(I18nKey::SyncObjectPathLabel, lang),
        problem.object_key,
        t(I18nKey::SyncRunLabel, lang),
        run
    )
}

/// 文件同步摘要的紧凑单行展示：最近时间 + 主要计数（恒显）
/// + 扩展计数（仅非零时出现）。纯函数，便于测试。
pub(crate) fn format_file_sync_summary(view: &FileSyncSummaryView, lang: i18n::Language) -> String {
    use chrono::TimeZone;
    let headline = match view.state {
        FileSyncStatus::NeedsAttention => t(I18nKey::FileSyncNeedsAttention, lang).to_string(),
        FileSyncStatus::Waiting => t(I18nKey::FileSyncWaitingStatus, lang).to_string(),
        _ => t(I18nKey::FileSyncLastRun, lang).to_string(),
    };
    let time = chrono::Local
        .timestamp_opt(view.updated_at, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "--".to_string());
    let mut parts = vec![format!("{headline} {time}")];
    for (key, value) in [
        (I18nKey::SyncUploaded, view.uploaded),
        (I18nKey::SyncDownloaded, view.downloaded),
        (I18nKey::SyncDeleted, view.deleted),
        (I18nKey::SyncFailures, view.failures),
    ] {
        parts.push(format!("{} {value}", t(key, lang)));
    }
    for (key, value) in [
        (I18nKey::SyncWaiting, view.waiting),
        (I18nKey::SyncPendingDownload, view.pending_download),
        (I18nKey::SyncConflicts, view.conflicts),
        (I18nKey::SyncUnknownDivergence, view.unknown_divergence),
        (I18nKey::SyncUnrecoverable, view.unrecoverable_missing),
    ] {
        if value > 0 {
            parts.push(format!("{} {value}", t(key, lang)));
        }
    }
    let counts = parts.join(" · ");
    match &view.failure {
        Some(failure) => format!(
            "{counts}\n{}",
            format_sync_failure(failure, &view.run_id, lang)
        ),
        None => counts,
    }
}

/// 摘要只含稳定标识；未知标识显示通用说明，不输出持久化正文。
pub(crate) fn format_sync_failure(
    failure: &models::sync::SyncFailure,
    run_id: &str,
    lang: Language,
) -> String {
    let stage = match failure.stage.as_str() {
        "download" => I18nKey::SyncStageDownload,
        "upload" => I18nKey::SyncStageUpload,
        "setup" => I18nKey::SyncStageSetup,
        _ => I18nKey::SyncStageFiles,
    };
    let reason = match failure.category.as_str() {
        "timeout" | "connection" => I18nKey::SyncErrorNetwork,
        "authentication" => I18nKey::SyncErrorAuthentication,
        "permission" | "read_only" => I18nKey::SyncErrorPermission,
        "disk_full" => I18nKey::SyncErrorDiskFull,
        "schema" | "invalid_remote_record" => I18nKey::SyncErrorData,
        _ => I18nKey::SyncOperationFailed,
    };
    format!(
        "{}: {}\n{}: {}",
        t(stage, lang),
        t(reason, lang),
        t(I18nKey::SyncRunLabel, lang),
        run_id
    )
}

pub(crate) fn sync_error_text(error: services::sync::SyncError, lang: Language) -> &'static str {
    use services::sync::SyncError;
    let key = match error {
        SyncError::Cancelled => I18nKey::SyncCancelled,
        SyncError::DocumentOpen => I18nKey::SyncDocumentOpen,
        SyncError::RecoveryRequired => I18nKey::SyncRecoveryRequired,
        SyncError::Busy => I18nKey::SyncSkippedBusy,
        SyncError::SetupRequired => I18nKey::SyncSetupRequired,
        SyncError::TargetChanged => I18nKey::SyncTargetChanged,
        SyncError::LocalChanged => I18nKey::SyncLocalChanged,
        SyncError::RemoteChanged => I18nKey::SyncRemoteChanged,
        SyncError::Unsupported => I18nKey::SyncUnsupported,
        SyncError::LocalUnavailable => I18nKey::SyncLocalUnavailable,
        SyncError::RemoteMissing => I18nKey::SyncRemoteMissing,
        SyncError::RemoteRecordMissing => I18nKey::SyncRemoteRecordMissing,
        SyncError::ConflictMissing => I18nKey::SyncConflictMissing,
        SyncError::ConflictChanged => I18nKey::SyncConflictChanged,
        SyncError::BackendUnavailable => I18nKey::SyncErrorBackend,
        SyncError::OperationFailed => I18nKey::SyncOperationFailed,
        SyncError::FileSyncIncomplete => I18nKey::FileSyncNeedsAttention,
        SyncError::SetupInterrupted => I18nKey::SyncSetupInterrupted,
    };
    t(key, lang)
}

pub(crate) fn sync_error_message(error: &anyhow::Error, lang: Language) -> &'static str {
    log::error!("Sync operation failed: {error:#}");
    sync_error_text(services::sync::SyncError::from_error(error), lang)
}

pub(crate) fn file_error_text(
    error: services::sync::FileSyncErrorKind,
    lang: Language,
) -> &'static str {
    use services::sync::FileSyncErrorKind;
    t(
        match error {
            FileSyncErrorKind::BackendDisabled => I18nKey::SyncErrorBackend,
            FileSyncErrorKind::ListFailed => I18nKey::SyncErrorList,
            FileSyncErrorKind::PreflightFailed => I18nKey::SyncOperationFailed,
            FileSyncErrorKind::TransferFailed => I18nKey::SyncErrorTransfer,
            FileSyncErrorKind::SummaryPersistFailed => I18nKey::SyncErrorSummary,
            FileSyncErrorKind::StateReadFailed => I18nKey::SyncStateReadFailed,
            FileSyncErrorKind::Internal => I18nKey::SyncOperationFailed,
        },
        lang,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::Language;

    #[test]
    fn conflict_actions_follow_known_counts_without_bypassing_setup_or_running_tasks() {
        for status in [
            DatabaseSyncStatus::Idle,
            DatabaseSyncStatus::Conflict,
            DatabaseSyncStatus::PartialFailure,
            DatabaseSyncStatus::Error("offline".into()),
        ] {
            assert!(super::review_database_conflicts(&status, 1));
            assert!(!super::review_database_conflicts(&status, 0));
        }
        assert!(!super::review_database_conflicts(
            &DatabaseSyncStatus::NeedsSetup,
            1
        ));
        assert!(!super::review_database_conflicts(
            &DatabaseSyncStatus::Syncing,
            1
        ));
    }

    #[test]
    fn diagnostic_translation_does_not_echo_unknown_persisted_text() {
        let failure = models::sync::SyncFailure {
            stage: "secret-stage".into(),
            category: "secret-token".into(),
        };
        let text = format_sync_failure(&failure, "run-1", Language::En);
        assert!(!text.contains("secret"));
        assert!(text.contains("run-1"));
    }

    fn summary_view() -> FileSyncSummaryView {
        FileSyncSummaryView {
            failure: None,
            problems: Vec::new(),
            uploaded: 0,
            downloaded: 0,
            deleted: 0,
            failures: 0,
            skipped: 0,
            waiting: 0,
            pending_download: 0,
            conflicts: 0,
            unknown_divergence: 0,
            unrecoverable_missing: 0,
            state: FileSyncStatus::Complete,
            run_id: "run-1".to_string(),
            updated_at: 1_700_000_000,
        }
    }

    #[test]
    fn file_sync_summary_always_shows_primary_counts() {
        let view = FileSyncSummaryView {
            failure: None,
            uploaded: 2,
            downloaded: 1,
            failures: 1,
            ..summary_view()
        };
        let out = format_file_sync_summary(&view, Language::En);
        assert!(out.starts_with("Last file sync"), "got: {out}");
        assert!(out.contains("Uploaded 2"), "got: {out}");
        assert!(out.contains("Downloaded 1"), "got: {out}");
        assert!(out.contains("Deleted 0"), "got: {out}");
        assert!(out.contains("Failed 1"), "got: {out}");
        assert!(!out.contains("Waiting"), "got: {out}");
        assert!(!out.contains("Pending download"), "got: {out}");
        assert!(!out.contains("Version Conflicts"), "got: {out}");
        assert!(!out.contains("Divergence"), "got: {out}");
        assert!(!out.contains("Unrecoverable"), "got: {out}");
    }

    #[test]
    fn file_sync_summary_shows_extended_counts_only_when_nonzero() {
        let view = FileSyncSummaryView {
            failure: None,
            uploaded: 1,
            waiting: 1,
            pending_download: 2,
            conflicts: 3,
            unknown_divergence: 4,
            unrecoverable_missing: 5,
            ..summary_view()
        };
        let out = format_file_sync_summary(&view, Language::En);
        assert!(out.contains("Waiting 1"), "got: {out}");
        assert!(out.contains("Pending download 2"), "got: {out}");
        assert!(out.contains("Version Conflicts 3"), "got: {out}");
        assert!(out.contains("Divergence 4"), "got: {out}");
        assert!(out.contains("Unrecoverable 5"), "got: {out}");
    }
}
