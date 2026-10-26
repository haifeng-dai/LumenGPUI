use crate::ui::dialogs::sync_setup::{SyncSetupTarget, sync_setup_content, sync_setup_dialog};
use crate::ui::dialogs::sync_status::sync_error_message;
use crate::ui::notification::{NotificationType, show_notification};
use gpui::prelude::*;
use gpui::{Window, div, px};
use gpui_component::{
    ActiveTheme, WindowExt,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, t};
use services::{
    database_sync::{DatabaseSetupDirection, DatabaseSyncTarget},
    sync::{DatabaseSyncStatus, FileSyncStatus},
};

impl super::super::MainWindow {
    pub(crate) fn open_sync_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::ui::dialogs::sync_status::SyncStatusDialog;
        let app = self.app.clone();
        let owner = cx.entity();
        let lang = app.current_language();
        let view = cx.new(|cx| SyncStatusDialog::new(app, owner, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            dialog
                .w(px(520.))
                .title(t(I18nKey::Sync, lang))
                .footer(div().hidden())
                .on_ok(|_, _, _| false)
                .content(move |content, _, _| content.child(view.clone()))
        });
    }

    pub(crate) fn open_file_sync_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let status = match self.app.sync_state.lock() {
            Ok(state) => state.file_sync_status.clone(),
            Err(_) => return,
        };
        if matches!(status, FileSyncStatus::InitializationRequired) {
            self.open_attachment_setup(window, cx);
        } else if self.app.sync_composite_flags().file_conflict_count > 0 {
            crate::ui::dialogs::literature_review::open_sync_review(
                self.app.clone(),
                cx.entity().downgrade(),
                window,
                cx,
            );
        } else {
            self.app.sync_service.request_attachment_sync();
        }
    }

    fn open_attachment_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.clone();
        let generation = app.sync_service.configuration_generation();
        let label = {
            let config = app.config.lock().unwrap();
            format!("{} / {}", config.webdav.endpoint, config.webdav.remote_path)
        };
        window.open_dialog(cx, move |dialog, _, _| {
            let app = app.clone();
            let label = label.clone();
            sync_setup_dialog(dialog).content(move |content, _, cx| {
                let app = app.clone();
                content.child(sync_setup_content(
                    SyncSetupTarget::WebDav(label.clone()),
                    None,
                    None,
                    app.current_language(),
                    move |use_local, window, cx| {
                        let app = app.clone();
                        let direction = if use_local {
                            models::file_sync::WebDavSetupDirection::UseLocal
                        } else {
                            models::file_sync::WebDavSetupDirection::UseRemote
                        };
                        let completion = app
                            .sync_service
                            .confirm_attachment_setup(generation, direction);
                        cx.spawn(async move |cx| {
                            let result = completion
                                .await
                                .unwrap_or(Err(services::sync::SyncError::SetupInterrupted));
                            cx.update(|cx| {
                                if let Err(error) = result
                                    && error != services::sync::SyncError::Cancelled
                                    && error != services::sync::SyncError::FileSyncIncomplete
                                {
                                    show_notification(
                                        NotificationType::Warning,
                                        crate::ui::dialogs::sync_status::sync_error_text(
                                            error,
                                            app.current_language(),
                                        ),
                                        cx,
                                    );
                                }
                            });
                        })
                        .detach();
                        window.close_dialog(cx);
                    },
                    cx,
                ))
            })
        });
    }

    pub(crate) fn open_database_sync_action(
        &mut self,
        status: DatabaseSyncStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if crate::ui::dialogs::sync_status::review_database_conflicts(
            &status,
            self.app.sync_composite_flags().database_conflict_count,
        ) {
            crate::ui::dialogs::literature_review::open_sync_review(
                self.app.clone(),
                cx.entity().downgrade(),
                window,
                cx,
            );
            return;
        }
        match status {
            DatabaseSyncStatus::NeedsSetup => self.open_database_setup(window, cx),
            DatabaseSyncStatus::PartialFailure
            | DatabaseSyncStatus::PendingLocalChanges
            | DatabaseSyncStatus::RemoteVersionRegression => {
                self.open_database_sync_summary(window, cx)
            }
            DatabaseSyncStatus::Idle
            | DatabaseSyncStatus::Conflict
            | DatabaseSyncStatus::Error(_) => {
                self.app.sync_service.request_database_sync();
            }
            DatabaseSyncStatus::Syncing => {}
        }
    }

    fn open_database_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.app.database_sync_target() {
            Ok(target) => target,
            Err(error) => {
                show_notification(
                    NotificationType::Error,
                    sync_error_message(&error, self.app.current_language()),
                    cx,
                );
                return;
            }
        };
        let app = self.app.clone();
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let app = app.clone();
            let target = target.clone();
            let owner = owner.clone();
            sync_setup_dialog(dialog).content(move |content, _, cx| {
                let app = app.clone();
                let target = target.clone();
                let owner = owner.clone();
                content.child(sync_setup_content(
                    SyncSetupTarget::Database(target.label.clone()),
                    None,
                    None,
                    app.current_language(),
                    move |use_local, window, cx| {
                        if let Some(owner) = owner.upgrade() {
                            owner.update(cx, |this, cx| {
                                this.confirm_database_direction(
                                    target.clone(),
                                    if use_local {
                                        DatabaseSetupDirection::UseLocal
                                    } else {
                                        DatabaseSetupDirection::UseRemote
                                    },
                                    window,
                                    cx,
                                );
                            });
                        }
                    },
                    cx,
                ))
            })
        });
    }

    fn confirm_database_direction(
        &self,
        target: DatabaseSyncTarget,
        direction: DatabaseSetupDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.clone();
        let lang = app.current_language();
        show_notification(NotificationType::Info, t(I18nKey::SyncQueued, lang), cx);
        // 关闭内部弹窗后，覆盖及结果通知继续运行。
        let completion = app.confirm_database_setup(target, direction);
        cx.spawn(async move |_, cx| {
            let result = completion
                .await
                .unwrap_or(Err(services::sync::SyncError::SetupInterrupted));
            cx.update(|cx| match result {
                Ok(()) => show_notification(
                    NotificationType::Success,
                    t(I18nKey::DatabaseSyncSetupComplete, lang),
                    cx,
                ),
                Err(services::sync::SyncError::Cancelled) => {}
                Err(error) => show_notification(
                    NotificationType::Warning,
                    crate::ui::dialogs::sync_status::sync_error_text(error, lang),
                    cx,
                ),
            });
        })
        .detach();
        window.close_dialog(cx);
    }

    fn open_database_sync_summary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = self.app.current_language();
        let summary = match self.app.database_sync_summary() {
            Ok(Some(summary)) => summary,
            Ok(None) => {
                show_notification(NotificationType::Info, t(I18nKey::SyncNoHistory, lang), cx);
                return;
            }
            Err(error) => {
                log::error!("Database sync summary read failed: {error:#}");
                show_notification(
                    NotificationType::Error,
                    t(I18nKey::SyncStateReadFailed, lang),
                    cx,
                );
                return;
            }
        };
        let app = self.app.clone();
        let lang = app.current_language();
        let title = if summary.version_regressions > 0 && summary.failures == 0 {
            I18nKey::DatabaseSyncRemoteVersionRegression
        } else if summary.superseded > 0 && summary.failures == 0 {
            I18nKey::DatabaseSyncPendingLocalChanges
        } else {
            I18nKey::DatabaseSyncPartialFailure
        };
        window.open_dialog(cx, move |dialog, _, _| {
            let app = app.clone();
            let summary = summary.clone();
            dialog
                .w(px(480.))
                .title(t(title, lang))
                .footer(div().hidden())
                .on_ok(|_, _, _| false)
                .content(move |content, _, cx| {
                    let mut stats = v_flex()
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .bg(cx.theme().muted)
                        .text_sm();
                    for (label, count) in [
                        (I18nKey::DatabaseSyncUploaded, summary.uploaded),
                        (I18nKey::DatabaseSyncDownloaded, summary.downloaded),
                        (I18nKey::DatabaseSyncConflictsCount, summary.conflicts),
                        (I18nKey::DatabaseSyncFailuresCount, summary.failures),
                        (I18nKey::DatabaseSyncPendingCount, summary.superseded),
                        (
                            I18nKey::DatabaseSyncVersionRegressionsCount,
                            summary.version_regressions,
                        ),
                    ] {
                        if count > 0 {
                            stats = stats.child(
                                h_flex()
                                    .justify_between()
                                    .child(t(label, lang))
                                    .child(count.to_string()),
                            );
                        }
                    }
                    if let Some(failure) = &summary.failure {
                        stats = stats.child(div().child(
                            crate::ui::dialogs::sync_status::format_sync_failure(
                                failure,
                                &summary.run_id,
                                lang,
                            ),
                        ));
                    }
                    if summary.remote_missing {
                        stats = stats.child(
                            div()
                                .text_color(cx.theme().danger)
                                .child(t(I18nKey::SyncRemoteRecordMissing, lang)),
                        );
                    }
                    let app = app.clone();
                    content
                        .child(
                            v_flex().gap_4().child(stats).child(
                                h_flex()
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        Button::new("database-sync-summary-close")
                                            .label(t(I18nKey::Close, lang))
                                            .ghost()
                                            .on_click(|_, window, cx| window.close_dialog(cx)),
                                    )
                                    .child(
                                        Button::new("database-sync-summary-retry")
                                            .label(t(I18nKey::Retry, lang))
                                            .primary()
                                            .on_click(move |_, window, cx| {
                                                app.sync_service.request_database_sync();
                                                window.close_dialog(cx);
                                            }),
                                    ),
                            ),
                        )
                        .text_color(cx.theme().foreground)
                })
        });
    }
}
