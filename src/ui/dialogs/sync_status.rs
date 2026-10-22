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

pub(crate) fn needs_attention(db: &DatabaseSyncStatus, file: &FileSyncStatus) -> bool {
    !matches!(db, DatabaseSyncStatus::Idle | DatabaseSyncStatus::Syncing)
        || !matches!(
            file,
            FileSyncStatus::Idle
                | FileSyncStatus::Complete
                | FileSyncStatus::Disabled
                | FileSyncStatus::Syncing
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
    let attachments = match file {
        FileSyncStatus::Disabled => I18nKey::SyncDisabled,
        FileSyncStatus::Idle | FileSyncStatus::Complete => I18nKey::SyncReady,
        FileSyncStatus::Syncing => I18nKey::SyncRunning,
        FileSyncStatus::WaitingForDatabaseSetup => I18nKey::DatabaseSyncNeedsSetup,
        FileSyncStatus::InitializationRequired | FileSyncStatus::UnidentifiedRemote => {
            I18nKey::SyncSetupRequired
        }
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
        let (db, file) = self
            .app
            .sync_state
            .lock()
            .map(|state| {
                (
                    state.database_sync_status.clone(),
                    state.file_sync_status.clone(),
                )
            })
            .unwrap_or((DatabaseSyncStatus::Idle, FileSyncStatus::Idle));
        let db_enabled = self
            .app
            .config
            .lock()
            .map(|config| config.database.use_remote)
            .unwrap_or(false);
        let lang = self.app.current_language();
        let (database, attachments) = status_text(&db, &file, db_enabled, lang);
        let running =
            matches!(db, DatabaseSyncStatus::Syncing) || matches!(file, FileSyncStatus::Syncing);
        let setup_required = matches!(db, DatabaseSyncStatus::NeedsSetup)
            || matches!(
                file,
                FileSyncStatus::InitializationRequired
                    | FileSyncStatus::UnidentifiedRemote
                    | FileSyncStatus::WaitingForDatabaseSetup
            );
        let owner = self.owner.clone();
        let file_owner = self.owner.clone();
        let settings_owner = self.owner.clone();
        let app = self.app.clone();
        let mut database_card = v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(cx.theme().muted)
            .child(div().text_sm().child(t(I18nKey::SyncMetadataTab, lang)))
            .child(div().text_sm().child(database));
        if let DatabaseSyncStatus::Error(error) = &db {
            database_card = database_card.child(div().text_sm().child(error.clone()));
        }
        if db_enabled
            && !matches!(
                db,
                DatabaseSyncStatus::Idle
                    | DatabaseSyncStatus::Syncing
                    | DatabaseSyncStatus::Error(_)
            )
        {
            database_card = database_card.child(
                Button::new("sync-database-details")
                    .label(t(I18nKey::SyncDetails, lang))
                    .ghost()
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        if let Some(owner) = owner.upgrade() {
                            owner.update(cx, |main, cx| {
                                main.open_database_sync_action(db.clone(), window, cx)
                            });
                        }
                    }),
            );
        }
        let summary = match self.app.file_sync_summary() {
            Ok(Some(summary)) => format_file_sync_summary(&summary, lang),
            Ok(None) => String::new(),
            Err(_) => t(I18nKey::FileSyncSummaryUnavailable, lang).to_string(),
        };
        let file_actionable = self.app.sync_composite_flags().file_conflict_count > 0
            || matches!(
                file,
                FileSyncStatus::InitializationRequired
                    | FileSyncStatus::UnidentifiedRemote
                    | FileSyncStatus::WaitingForDatabaseSetup
                    | FileSyncStatus::Error(services::sync::FileSyncErrorKind::PreflightFailed)
            );
        v_flex()
            .id("sync-status-details")
            .w_full()
            .max_h(px(480.))
            .overflow_y_scroll()
            .gap_3()
            .child(database_card)
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .bg(cx.theme().muted)
                    .child(div().text_sm().child(t(I18nKey::Attachments, lang)))
                    .child(div().text_sm().child(attachments))
                    .when(!summary.is_empty(), |card| {
                        card.child(div().text_xs().child(summary))
                    })
                    .when(file_actionable, |card| {
                        card.child(
                            Button::new("sync-file-details")
                                .label(t(I18nKey::SyncDetails, lang))
                                .ghost()
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    if let Some(owner) = file_owner.upgrade() {
                                        owner.update(cx, |main, cx| {
                                            main.open_file_sync_action(window, cx)
                                        });
                                    }
                                }),
                        )
                    }),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("sync-settings")
                            .label(t(I18nKey::Settings, lang))
                            .ghost()
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                if let Some(owner) = settings_owner.upgrade() {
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
                    )
                    .child(
                        Button::new("sync-retry")
                            .label(t(I18nKey::Sync, lang))
                            .primary()
                            .disabled(running || setup_required)
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                let app = app.clone();
                                crate::RUNTIME.spawn(async move {
                                    app.sync_service.force_sync().await;
                                });
                            }),
                    ),
            )
    }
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
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::Language;

    fn summary_view(
        uploaded: usize,
        downloaded: usize,
        deleted: usize,
        failures: usize,
        waiting: usize,
        pending_download: usize,
        conflicts: usize,
        unknown_divergence: usize,
        unrecoverable_missing: usize,
        updated_at: i64,
    ) -> FileSyncSummaryView {
        FileSyncSummaryView {
            uploaded,
            downloaded,
            deleted,
            skipped: 0,
            waiting,
            pending_download,
            unrecoverable_missing,
            conflicts,
            unknown_divergence,
            failures,
            state: FileSyncStatus::Complete,
            run_id: "run-1".to_string(),
            file_library_id: None,
            updated_at,
        }
    }

    #[test]
    fn file_sync_summary_always_shows_primary_counts() {
        let view = summary_view(2, 1, 0, 1, 0, 0, 0, 0, 0, 1_700_000_000);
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
        let view = summary_view(1, 0, 0, 0, 1, 2, 3, 4, 5, 1_700_000_000);
        let out = format_file_sync_summary(&view, Language::En);
        assert!(out.contains("Waiting 1"), "got: {out}");
        assert!(out.contains("Pending download 2"), "got: {out}");
        assert!(out.contains("Version Conflicts 3"), "got: {out}");
        assert!(out.contains("Divergence 4"), "got: {out}");
        assert!(out.contains("Unrecoverable 5"), "got: {out}");
    }
}
