use crate::ui::dialogs::sync_setup::{SyncSetupTarget, sync_setup_content, sync_setup_dialog};
use crate::ui::dialogs::sync_status::sync_error_message;
use crate::ui::notification::{NotificationType, show_notification};
use gpui::prelude::*;
use gpui::{FontWeight, SharedString, Window, div, px};
use gpui_component::{
    ActiveTheme, Disableable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, t};
use models::sync::SyncConflictConfirmation;
use services::{
    app::MainApp,
    database_sync::{DatabaseSetupDirection, DatabaseSyncTarget},
    sync::{DatabaseSyncStatus, FileSyncStatus},
};
use std::sync::Arc;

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
            self.open_file_sync_conflicts(window, cx);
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
                                        NotificationType::Error,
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
        match status {
            DatabaseSyncStatus::NeedsSetup => self.open_database_setup(window, cx),
            DatabaseSyncStatus::Conflict => self.open_database_sync_conflicts(window, cx),
            DatabaseSyncStatus::PartialFailure
            | DatabaseSyncStatus::PendingLocalChanges
            | DatabaseSyncStatus::RemoteVersionRegression => {
                self.open_database_sync_summary(window, cx)
            }
            DatabaseSyncStatus::Idle | DatabaseSyncStatus::Error(_) => {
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
                    NotificationType::Error,
                    crate::ui::dialogs::sync_status::sync_error_text(error, lang),
                    cx,
                ),
            });
        })
        .detach();
        window.close_dialog(cx);
    }

    fn open_database_sync_conflicts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let conflicts = match self.app.list_database_sync_conflicts() {
            Ok(conflicts) => conflicts,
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
        let lang = app.current_language();
        let view = cx.new(|_| DatabaseSyncConflictDialog::new(app, conflicts));
        window.open_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            dialog
                .w(px(700.))
                .title(t(I18nKey::DatabaseSyncConflict, lang))
                .footer(div().hidden())
                .on_ok(|_, _, _| false)
                .content(move |content, _, _| content.child(view.clone()))
        });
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

    /// UI-002 / OBS-001: 打开文件冲突列表
    fn open_file_sync_conflicts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let conflicts = match self.app.list_attachment_file_conflicts() {
            Ok(conflicts) => conflicts,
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
        let lang = app.current_language();
        let owner = cx.entity().downgrade();
        let view = cx.new(|_| FileSyncConflictDialog::new(app, conflicts, owner));
        window.open_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            dialog
                .w(px(700.))
                .title(t(I18nKey::FileSyncNeedsAttention, lang))
                .footer(div().hidden())
                .on_ok(|_, _, _| false)
                .content(move |content, _, _| content.child(view.clone()))
        });
    }
}

struct FileSyncConflictDialog {
    app: Arc<MainApp>,
    owner: gpui::WeakEntity<super::super::MainWindow>,
    pending: std::collections::HashSet<String>,
    conflicts: Vec<models::file_sync::AttachmentFileConflict>,
}

impl FileSyncConflictDialog {
    fn new(
        app: Arc<MainApp>,
        conflicts: Vec<models::file_sync::AttachmentFileConflict>,
        owner: gpui::WeakEntity<super::super::MainWindow>,
    ) -> Self {
        Self {
            app,
            conflicts,
            owner,
            pending: std::collections::HashSet::new(),
        }
    }
}

impl Render for FileSyncConflictDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let lang = self.app.current_language();
        let app = self.app.clone();
        let this = cx.entity().downgrade();
        v_flex()
            .id("file-sync-conflicts")
            .w_full()
            .max_h(px(480.))
            .overflow_y_scroll()
            .gap_3()
            .children(self.conflicts.iter().map(|c| {
                let short_id = if c.attachment_id.len() > 8 {
                    format!("{}…", c.attachment_id.chars().take(8).collect::<String>())
                } else {
                    c.attachment_id.clone()
                };
                let short_hash = if c.local_sha256.len() > 12 {
                    format!("{}…", &c.local_sha256[..12])
                } else {
                    c.local_sha256.clone()
                };
                let reason = if c.target_fingerprint.starts_with("legacy:") {
                    t(I18nKey::SyncLegacyRecovery, lang).to_string()
                } else {
                    match c.reason.as_str() {
                        "file_conflict" => t(I18nKey::SyncConflicts, lang).to_string(),
                        "unknown_divergence" => t(I18nKey::SyncUnknownDivergence, lang).to_string(),
                        "recovery_required" => t(I18nKey::SyncRecoveryRequired, lang).to_string(),
                        _ => t(I18nKey::FileSyncNeedsAttention, lang).to_string(),
                    }
                };
                let att_id = c.attachment_id.clone();
                let att_id2 = c.attachment_id.clone();
                let target_id = c.target_fingerprint.clone();
                let reason_id = c.reason.clone();
                let app = app.clone();
                let this = this.clone();
                let this2 = this.clone();
                let keep_app = app.clone();
                let remote_app = app.clone();
                let recheck_app = app.clone();
                let keep_att_id = att_id.clone();
                let remote_att_id = att_id2.clone();
                let recheck_att_id = att_id2.clone();
                let keep_target_id = target_id.clone();
                let remote_target_id = target_id.clone();
                let recheck_target_id = target_id.clone();
                let keep_reason_id = reason_id.clone();
                let remote_reason_id = reason_id.clone();
                let recheck_reason_id = reason_id.clone();
                let owner = self.owner.clone();
                let pending = self.pending.contains(&c.attachment_id)
                    || c.target_fingerprint.starts_with("legacy:");
                let recovery_app = app.clone();
                let recovery_id = c.attachment_id.clone();
                let remote_this = this2.clone();
                let recheck_this = this2.clone();
                div()
                    .p_3()
                    .border_1()
                    .border_color(theme.border)
                    .rounded_md()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(SharedString::from(format!("{} · {reason}", short_id))),
                    )
                    .child(div().text_xs().text_color(theme.muted_foreground).child(
                        SharedString::from(format!(
                            "{}: {} · {}: {short_hash}",
                            t(I18nKey::SyncRemoteVersion, lang),
                            c.remote_version,
                            t(I18nKey::SyncLocalHash, lang)
                        )),
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(t(I18nKey::SyncPdfUpdateWarning, lang)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("recovery-{}", c.attachment_id)))
                            .label(t(I18nKey::SyncRetainedFiles, lang))
                            .ghost()
                            .on_click(move |_, _, cx| {
                                match recovery_app
                                    .sync_service
                                    .attachment_recovery_directories(&recovery_id)
                                {
                                    Ok(paths) => {
                                        for path in paths {
                                            cx.reveal_path(&path.join("recovery.json"));
                                        }
                                    }
                                    Err(error) => show_notification(
                                        NotificationType::Error,
                                        sync_error_message(&error, lang),
                                        cx,
                                    ),
                                }
                            }),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .mt_2()
                            .child(
                                Button::new(SharedString::from(format!("dismiss-{att_id2}")))
                                    .disabled(pending)
                                    .label(t(I18nKey::SyncKeepLocal, lang))
                                    .ghost()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        let app = keep_app.clone();
                                        let att_id = keep_att_id.clone();
                                        let target_id = keep_target_id.clone();
                                        let reason_id = keep_reason_id.clone();
                                        let this = this.clone();
                                        cx.spawn(async move |_, cx| {
                                            if let Err(error) = app
                                                .resolve_attachment_file_conflict_keep_local(
                                                    &att_id, &target_id, &reason_id,
                                                )
                                                .await
                                            {
                                                log::error!("采用本地文件失败: {error}");
                                                if let Some(this) = this.upgrade() {
                                                    this.update(cx, |_, cx| {
                                                        show_notification(
                                                            NotificationType::Error,
                                                            sync_error_message(&error, lang),
                                                            cx,
                                                        );
                                                    });
                                                }
                                                return;
                                            }
                                            if let Some(this) = this.upgrade() {
                                                this.update(cx, |dialog, cx| {
                                                    dialog.conflicts = dialog
                                                        .app
                                                        .list_attachment_file_conflicts()
                                                        .unwrap_or_default();
                                                    cx.notify();
                                                });
                                            }
                                        })
                                        .detach();
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("remote-{att_id2}")))
                                    .disabled(pending)
                                    .label(t(I18nKey::SyncTakeRemote, lang))
                                    .ghost()
                                    .on_click(cx.listener(move |dialog, _, _, cx| {
                                        if !dialog.pending.insert(remote_att_id.clone()) {
                                            return;
                                        }
                                        let app = remote_app.clone();
                                        let att_id = remote_att_id.clone();
                                        let target_id = remote_target_id.clone();
                                        let reason_id = remote_reason_id.clone();
                                        let this = remote_this.clone();
                                        let owner = owner.clone();
                                        let reopen = owner.upgrade().and_then(|main| {
                                            main.update(cx, |main, cx| {
                                                main.close_attachment_reader_for_update(&att_id, cx)
                                            })
                                        });
                                        cx.notify();
                                        cx.spawn(async move |_, cx| {
                                            let result = async {
                                                if let Some((_, path)) = &reopen {
                                                    services::pdf::wait_for_document_close(path)
                                                        .await?;
                                                }
                                                app.resolve_attachment_file_conflict_take_remote(
                                                    &att_id, &target_id, &reason_id,
                                                )
                                                .await
                                            }
                                            .await;
                                            let succeeded = result.is_ok();
                                            cx.update(|cx| {
                                                if let Err(error) = &result {
                                                    show_notification(
                                                        NotificationType::Error,
                                                        sync_error_message(error, lang),
                                                        cx,
                                                    );
                                                }
                                                if let Some(dialog) = this.upgrade() {
                                                    dialog.update(cx, |dialog, cx| {
                                                        dialog.pending.remove(&att_id);
                                                        if succeeded {
                                                            match dialog
                                                                .app
                                                                .list_attachment_file_conflicts()
                                                            {
                                                                Ok(conflicts) => {
                                                                    dialog.conflicts = conflicts
                                                                }
                                                                Err(error) => show_notification(
                                                                    NotificationType::Error,
                                                                    sync_error_message(
                                                                        &error, lang,
                                                                    ),
                                                                    cx,
                                                                ),
                                                            }
                                                        }
                                                        cx.notify();
                                                    });
                                                }
                                                if succeeded
                                                    && let Some((literature, path)) = reopen
                                                    && let Some(main) = owner.upgrade()
                                                {
                                                    main.update(cx, |main, cx| {
                                                        main.open_pdf_viewer_with_path(
                                                            literature,
                                                            Some(path),
                                                            cx,
                                                        )
                                                    });
                                                }
                                            });
                                        })
                                        .detach();
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("recheck-{att_id2}")))
                                    .disabled(pending)
                                    .label(t(I18nKey::CheckLocalFiles, lang))
                                    .ghost()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        let app = recheck_app.clone();
                                        let att_id = recheck_att_id.clone();
                                        let target_id = recheck_target_id.clone();
                                        let reason_id = recheck_reason_id.clone();
                                        let this = recheck_this.clone();
                                        cx.spawn(async move |_, cx| {
                                            if let Err(error) = app
                                                .recheck_attachment_file_conflict(
                                                    &att_id, &target_id, &reason_id,
                                                )
                                                .await
                                            {
                                                log::error!("重新检查文件冲突失败: {error}");
                                                if let Some(this) = this.upgrade() {
                                                    this.update(cx, |_, cx| {
                                                        show_notification(
                                                            NotificationType::Error,
                                                            sync_error_message(&error, lang),
                                                            cx,
                                                        );
                                                    });
                                                }
                                                return;
                                            }
                                            if let Some(this) = this.upgrade() {
                                                this.update(cx, |dialog, cx| {
                                                    dialog.conflicts = dialog
                                                        .app
                                                        .list_attachment_file_conflicts()
                                                        .unwrap_or_default();
                                                    cx.notify();
                                                });
                                            }
                                        })
                                        .detach();
                                    })),
                            ),
                    )
            }))
            .child(
                h_flex().justify_end().child(
                    Button::new("file-conflicts-close")
                        .label(t(I18nKey::Cancel, lang))
                        .ghost()
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    }
}

struct DatabaseSyncConflictDialog {
    app: Arc<MainApp>,
    conflicts: Vec<SyncConflictConfirmation>,
    pending: std::collections::HashSet<String>,
}

impl DatabaseSyncConflictDialog {
    fn new(app: Arc<MainApp>, conflicts: Vec<SyncConflictConfirmation>) -> Self {
        Self {
            app,
            conflicts,
            pending: std::collections::HashSet::new(),
        }
    }
    fn resolve_conflict(
        &mut self,
        entity_type: String,
        entity_id: String,
        use_remote: bool,
        cx: &mut Context<Self>,
    ) {
        let key = format!("{entity_type}-{entity_id}");
        if !self.pending.insert(key.clone()) {
            return;
        }
        let Some(expected) = self
            .conflicts
            .iter()
            .find(|entry| {
                entry.conflict.entity_type == entity_type && entry.conflict.entity_id == entity_id
            })
            .cloned()
        else {
            self.pending.remove(&key);
            return;
        };
        let completion = if use_remote {
            self.app.choose_remote_database_conflict(expected)
        } else {
            self.app.keep_local_database_conflict(expected)
        };
        let lang = self.app.current_language();
        cx.notify();
        cx.spawn(async move |dialog, cx| {
            let result = completion
                .await
                .unwrap_or(Err(services::sync::SyncError::SetupInterrupted));
            let _ = dialog.update(cx, |dialog, cx| {
                dialog.pending.remove(&key);
                match result {
                    Ok(()) => dialog.conflicts.retain(|entry| {
                        entry.conflict.entity_type != entity_type
                            || entry.conflict.entity_id != entity_id
                    }),
                    Err(error) => {
                        if error == services::sync::SyncError::ConflictChanged {
                            match dialog.app.list_database_sync_conflicts() {
                                Ok(conflicts) => dialog.conflicts = conflicts,
                                Err(refresh_error) => {
                                    log::error!("Conflict refresh failed: {refresh_error:#}")
                                }
                            }
                        }
                        show_notification(
                            NotificationType::Error,
                            crate::ui::dialogs::sync_status::sync_error_text(error, lang),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for DatabaseSyncConflictDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let lang = self.app.current_language();
        let this = cx.entity().downgrade();
        v_flex()
            .id("database-sync-conflict-list")
            .w_full()
            .max_h(px(480.))
            .overflow_y_scroll()
            .gap_3()
            .children(self.conflicts.iter().map(|confirmation| {
                let conflict = &confirmation.conflict;
                let entity_type = conflict.entity_type.clone();
                let entity_id = conflict.entity_id.clone();
                let local_entity_type = entity_type.clone();
                let local_entity_id = entity_id.clone();
                let remote_this = this.clone();
                let local_this = this.clone();
                let key = format!("{}-{}", conflict.entity_type, conflict.entity_id);
                // UI-001: 知情展示 — 可识别名称、时间、两侧关键字段
                let local_val: serde_json::Value =
                    serde_json::from_str(confirmation.local_record.as_deref().unwrap_or("null"))
                        .unwrap_or_default();
                let remote_val: serde_json::Value =
                    serde_json::from_str(&conflict.remote_record).unwrap_or_default();
                let display_name = local_val
                    .get("title")
                    .or_else(|| local_val.get("name"))
                    .or_else(|| remote_val.get("title"))
                    .or_else(|| remote_val.get("name"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| {
                        if entity_id.len() > 12 {
                            format!("{}…", entity_id.chars().take(12).collect::<String>())
                        } else {
                            entity_id.clone()
                        }
                    });
                let local_fields = conflict_display_fields(local_val);
                let remote_fields = conflict_display_fields(remote_val);
                let mut fields: Vec<_> = local_fields
                    .keys()
                    .chain(remote_fields.keys())
                    .cloned()
                    .collect();
                fields.sort();
                fields.dedup();
                let mut field_diff = String::new();
                for field in fields {
                    let local = local_fields.get(&field).unwrap_or(&serde_json::Value::Null);
                    let remote = remote_fields
                        .get(&field)
                        .unwrap_or(&serde_json::Value::Null);
                    if local != remote {
                        let label = match field.as_str() {
                            "title" => t(I18nKey::Title, lang),
                            "authors" => t(I18nKey::Authors, lang),
                            "year" => t(I18nKey::Year, lang),
                            "type" => t(I18nKey::Type, lang),
                            "journal" => t(I18nKey::Journal, lang),
                            "doi" => t(I18nKey::Doi, lang),
                            "abstract_text" => t(I18nKey::Abstract, lang),
                            "publisher" => t(I18nKey::Publisher, lang),
                            "url" => t(I18nKey::Url, lang),
                            "volume" => t(I18nKey::Volume, lang),
                            "issue" => t(I18nKey::Issue, lang),
                            "pages" => t(I18nKey::Pages, lang),
                            "name" => t(I18nKey::SyncFieldName, lang),
                            "is_read" => t(I18nKey::SyncFieldRead, lang),
                            "is_added_to_library" => t(I18nKey::SyncFieldAdded, lang),
                            "is_deleted" => t(I18nKey::SyncFieldDeleted, lang),
                            "file_size" => t(I18nKey::SyncFieldSize, lang),
                            "file_name" => t(I18nKey::Attachment, lang),
                            "is_main" => t(I18nKey::MainFile, lang),
                            "sort_order" => t(I18nKey::SyncFieldOrder, lang),
                            "published_at" | "last_updated_at" => t(I18nKey::SyncFieldDate, lang),
                            "update_interval" => t(I18nKey::SyncFieldInterval, lang),
                            "folder_type" | "feed_type" | "kind" => t(I18nKey::Type, lang),
                            "content" | "note" => t(I18nKey::Notes, lang),
                            "color" => t(I18nKey::SyncFieldColor, lang),
                            "rating" => t(I18nKey::SyncFieldRating, lang),
                            "reading_status" => t(I18nKey::SyncReadingStatus, lang),
                            "range" | "rect_x" | "rect_y" | "rect_w" | "rect_h" | "page" => {
                                t(I18nKey::SyncFieldGeometry, lang)
                            }
                            key if key.ends_with("_id") => t(I18nKey::SyncFieldReference, lang),
                            _ => t(I18nKey::SyncFieldOther, lang),
                        };
                        field_diff.push_str(&format!(
                            "{label}\n{}: {}\n{}: {}\n",
                            t(I18nKey::LocalData, lang),
                            conflict_field_value(&field, local, lang),
                            t(I18nKey::RemoteData, lang),
                            conflict_field_value(&field, remote, lang)
                        ));
                    }
                }
                if field_diff.is_empty() {
                    field_diff = t(I18nKey::DatabaseSyncVersionOnlyConflict, lang).to_string();
                }
                let detected = chrono::DateTime::from_timestamp(conflict.detected_at, 0)
                    .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| conflict.detected_at.to_string());
                div()
                    .p_3()
                    .border_1()
                    .border_color(theme.border)
                    .rounded_md()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(SharedString::from(format!(
                                "{} · {}",
                                t(
                                    match entity_type.as_str() {
                                        "tags" => I18nKey::Tags,
                                        "literatures" => I18nKey::AllLiterature,
                                        "folders" => I18nKey::Folders,
                                        _ => I18nKey::DatabaseSyncConflict,
                                    },
                                    lang
                                ),
                                display_name
                            ))),
                    )
                    .child(div().text_xs().text_color(theme.muted_foreground).child(
                        SharedString::from(format!(
                            "{} {} · v{}",
                            t(I18nKey::DatabaseSyncConflict, lang),
                            detected,
                            conflict.remote_version
                        )),
                    ))
                    .when(confirmation.local_record.is_none(), |card| {
                        card.child(div().child(t(I18nKey::SyncLocalUnavailable, lang)))
                    })
                    .child(div().mt_2().text_sm().child(SharedString::from(field_diff)))
                    .child(
                        h_flex()
                            .gap_2()
                            .mt_2()
                            .child(
                                Button::new(SharedString::from(format!("remote-{key}")))
                                    .label(t(I18nKey::UseRemoteDatabase, lang))
                                    .primary()
                                    .disabled(
                                        self.pending.contains(&key)
                                            || confirmation.local_record.is_none(),
                                    )
                                    .on_click(move |_, _, cx| {
                                        if let Some(dialog) = remote_this.upgrade() {
                                            dialog.update(cx, |dialog, cx| {
                                                dialog.resolve_conflict(
                                                    local_entity_type.clone(),
                                                    local_entity_id.clone(),
                                                    true,
                                                    cx,
                                                )
                                            });
                                        }
                                    }),
                            )
                            .child(
                                Button::new(SharedString::from(format!("local-{key}")))
                                    .label(t(I18nKey::LocalData, lang))
                                    .ghost()
                                    .disabled(
                                        self.pending.contains(&key)
                                            || confirmation.local_record.is_none(),
                                    )
                                    .on_click(move |_, _, cx| {
                                        if let Some(dialog) = local_this.upgrade() {
                                            dialog.update(cx, |dialog, cx| {
                                                dialog.resolve_conflict(
                                                    entity_type.clone(),
                                                    entity_id.clone(),
                                                    false,
                                                    cx,
                                                )
                                            });
                                        }
                                    }),
                            ),
                    )
            }))
            .child(
                Button::new("database-sync-conflicts-close")
                    .label(t(I18nKey::Close, lang))
                    .ghost()
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
    }
}

/// Present model and database payloads in the same form, without changing conflict decisions.
fn conflict_display_fields(value: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    use serde_json::Value;
    let mut fields = value.as_object().cloned().unwrap_or_default();
    if let Some(kind) = fields.remove("literature_type") {
        fields.insert("type".into(), kind);
    }
    if let Some(publication) = fields.remove("publication") {
        fields.insert(
            "publication_id".into(),
            publication.get("id").cloned().unwrap_or(Value::Null),
        );
    }
    for field in ["attachments", "tags", "folder_ids"]
        .into_iter()
        .chain(models::sync::ATTACHMENT_LOCAL_FIELDS)
    {
        fields.remove(field);
    }
    for field in [
        "version",
        "synced_version",
        "is_dirty",
        "created_at",
        "updated_at",
        "added_at",
        "id",
    ] {
        fields.remove(field);
    }
    for (key, value) in &mut fields {
        if matches!(key.as_str(), "authors" | "type" | "range" | "kind")
            && let Some(encoded) = value.as_str()
            && let Ok(decoded) = serde_json::from_str::<Value>(encoded)
        {
            *value = decoded;
        }
        if key == "authors"
            && let Some(authors) = value.as_array()
        {
            *value = Value::Array(authors.iter().map(|author| {
                serde_json::json!({"first_name":author.get("first_name"),"middle_name":author.get("middle_name"),"last_name":author.get("last_name")})
            }).collect());
        }
        if key.starts_with("is_")
            && let Some(number) = value.as_i64()
        {
            *value = Value::Bool(number != 0);
        }
    }
    fields
}

fn conflict_display_value(value: &serde_json::Value, lang: i18n::Language) -> String {
    use serde_json::Value;
    match value {
        Value::Null => "—".into(),
        Value::Bool(value) => t(
            if *value {
                I18nKey::SyncYes
            } else {
                I18nKey::SyncNo
            },
            lang,
        )
        .into(),
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                if let Some(author) = item.as_object() {
                    ["first_name", "middle_name", "last_name"]
                        .into_iter()
                        .filter_map(|key| author.get(key).and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    conflict_display_value(item, lang)
                }
            })
            .collect::<Vec<_>>()
            .join("; "),
        Value::Object(fields) => fields
            .iter()
            .map(|(_, value)| conflict_display_value(value, lang))
            .collect::<Vec<_>>()
            .join(", "),
        _ => value.to_string(),
    }
}

fn conflict_field_value(field: &str, value: &serde_json::Value, lang: i18n::Language) -> String {
    use i18n::LiteratureTypeExt;
    if field == "type"
        && let Ok(kind) = serde_json::from_value::<models::LiteratureType>(value.clone())
    {
        return t(kind.i18n_key(), lang).into();
    }
    if field == "kind"
        && let Some(kind) = value.as_str()
    {
        let key = match kind {
            "Highlight" => Some(I18nKey::Highlight),
            "Underline" => Some(I18nKey::Underline),
            "Rectangle" => Some(I18nKey::RectangleAnnotation),
            _ => None,
        };
        if let Some(key) = key {
            return t(key, lang).into();
        }
    }
    if field == "reading_status"
        && let Some(status) = value.as_str()
    {
        let key = match status {
            "Unread" => Some(I18nKey::Unread),
            "ToRead" => Some(I18nKey::SyncToRead),
            "Reading" => Some(I18nKey::StatusReading),
            "Read" => Some(I18nKey::StatusRead),
            _ => None,
        };
        if let Some(key) = key {
            return t(key, lang).into();
        }
    }
    if field == "color"
        && let Ok(color) = serde_json::from_value::<models::AnnotationColor>(value.clone())
    {
        return color.to_hex().into();
    }
    conflict_display_value(value, lang)
}
