use crate::ui::dialogs::sync_setup::{SyncSetupTarget, sync_setup_content, sync_setup_dialog};
use crate::ui::notification::{NotificationType, show_notification};
use gpui::prelude::*;
use gpui::{FontWeight, SharedString, Window, div, px};
use gpui_component::{
    ActiveTheme, WindowExt,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, t};
use models::sync::SyncConflict;
use services::{
    app::MainApp,
    database_sync::{DatabaseSetupDirection, DatabaseSyncTarget},
    sync::{DatabaseSyncStatus, FileSyncErrorKind, FileSyncStatus},
};
use std::sync::Arc;

impl super::super::MainWindow {
    pub(crate) fn open_sync_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::ui::dialogs::sync_status::{SyncStatusDialog, needs_attention};
        let enabled = self
            .app
            .config
            .lock()
            .map(|config| {
                config.database.use_remote || config.webdav.enabled || config.google_drive.enabled
            })
            .unwrap_or(false);
        if !enabled {
            self.open_settings_modal(cx, Some(crate::ui::views::settings::SettingsTab::Sync));
            return;
        }
        let (db, file) = match self.app.sync_state.lock() {
            Ok(state) => (
                state.database_sync_status.clone(),
                state.file_sync_status.clone(),
            ),
            Err(_) => return,
        };
        let flags = self.app.sync_composite_flags();
        if !flags.running
            && !needs_attention(&db, &file)
            && flags.file_conflict_count == 0
            && flags.database_conflict_count == 0
            && flags.unrecoverable_count == 0
        {
            let app = self.app.clone();
            crate::RUNTIME.spawn(async move {
                app.sync_service.force_sync().await;
            });
            return;
        }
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
        if self.app.sync_composite_flags().file_conflict_count > 0 {
            self.open_file_sync_conflicts(window, cx);
        } else if matches!(
            status,
            FileSyncStatus::InitializationRequired
                | FileSyncStatus::UnidentifiedRemote
                | FileSyncStatus::WaitingForDatabaseSetup
                | FileSyncStatus::Error(FileSyncErrorKind::PreflightFailed)
        ) {
            self.open_settings_modal(cx, Some(crate::ui::views::settings::SettingsTab::Sync));
        } else {
            // Details are already shown in the overview; no file-only retry shortcut.
            self.open_sync_action(window, cx);
        }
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
                let app = self.app.clone();
                crate::RUNTIME.spawn(async move { app.sync_service.force_sync().await });
            }
            DatabaseSyncStatus::Syncing => {}
        }
    }

    fn open_database_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.app.database_sync_target() {
            Ok(target) => target,
            Err(error) => {
                show_notification(NotificationType::Error, error.to_string(), cx);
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
        show_notification(
            NotificationType::Info,
            t(I18nKey::DatabaseSyncInProgress, lang),
            cx,
        );
        // 关闭内部弹窗后，覆盖及结果通知继续运行。
        cx.spawn(async move |_, cx| {
            let result = app.confirm_database_setup(target, direction).await;
            cx.update(|cx| match result {
                Ok(()) => show_notification(
                    NotificationType::Success,
                    t(I18nKey::DatabaseSyncSetupComplete, lang),
                    cx,
                ),
                Err(error) => show_notification(NotificationType::Error, error.to_string(), cx),
            });
        })
        .detach();
        window.close_dialog(cx);
    }

    fn open_database_sync_conflicts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let conflicts = match self.app.list_database_sync_conflicts() {
            Ok(conflicts) => conflicts,
            Err(error) => {
                show_notification(NotificationType::Error, error.to_string(), cx);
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
        let summary = self
            .app
            .database_sync_summary()
            .ok()
            .flatten()
            .unwrap_or_default();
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
                                                let app = app.clone();
                                                crate::RUNTIME.spawn(async move {
                                                    app.sync_service.force_sync().await
                                                });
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
                show_notification(NotificationType::Error, error.to_string(), cx);
                return;
            }
        };
        let app = self.app.clone();
        let lang = app.current_language();
        let view = cx.new(|_| FileSyncConflictDialog::new(app, conflicts));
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
    conflicts: Vec<models::file_sync::AttachmentFileConflict>,
}

impl FileSyncConflictDialog {
    fn new(app: Arc<MainApp>, conflicts: Vec<models::file_sync::AttachmentFileConflict>) -> Self {
        Self { app, conflicts }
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
                let reason = match c.reason.as_str() {
                    "file_conflict" => t(I18nKey::SyncConflicts, lang).to_string(),
                    "unknown_divergence" => t(I18nKey::SyncUnknownDivergence, lang).to_string(),
                    other => other.to_string(),
                };
                let att_id = c.attachment_id.clone();
                let att_id2 = c.attachment_id.clone();
                let lib_id = c.file_library_id.clone();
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
                let keep_lib_id = lib_id.clone();
                let remote_lib_id = lib_id.clone();
                let recheck_lib_id = lib_id.clone();
                let keep_reason_id = reason_id.clone();
                let remote_reason_id = reason_id.clone();
                let recheck_reason_id = reason_id.clone();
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
                            "remote={} local_hash={short_hash}",
                            c.remote_version
                        )),
                    ))
                    .child(
                        h_flex()
                            .gap_2()
                            .mt_2()
                            .child(
                                Button::new(SharedString::from(format!("dismiss-{att_id2}")))
                                    .label("采用本地")
                                    .ghost()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        let app = keep_app.clone();
                                        let att_id = keep_att_id.clone();
                                        let lib_id = keep_lib_id.clone();
                                        let reason_id = keep_reason_id.clone();
                                        let this = this.clone();
                                        cx.spawn(async move |_, cx| {
                                            if let Err(error) = app
                                                .resolve_attachment_file_conflict_keep_local(
                                                    &att_id, &lib_id, &reason_id,
                                                )
                                                .await
                                            {
                                                log::error!("采用本地文件失败: {error}");
                                                if let Some(this) = this.upgrade() {
                                                    this.update(cx, |_, cx| {
                                                        show_notification(
                                                            NotificationType::Error,
                                                            format!("采用本地失败: {error}"),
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
                                    .label("采用远端")
                                    .ghost()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        let app = remote_app.clone();
                                        let att_id = remote_att_id.clone();
                                        let lib_id = remote_lib_id.clone();
                                        let reason_id = remote_reason_id.clone();
                                        let this = remote_this.clone();
                                        cx.spawn(async move |_, cx| {
                                            if let Err(error) = app
                                                .resolve_attachment_file_conflict_take_remote(
                                                    &att_id, &lib_id, &reason_id,
                                                )
                                                .await
                                            {
                                                log::error!("采用远端文件失败: {error}");
                                                if let Some(this) = this.upgrade() {
                                                    this.update(cx, |_, cx| {
                                                        show_notification(
                                                            NotificationType::Error,
                                                            format!("采用远端失败: {error}"),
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
                                Button::new(SharedString::from(format!("recheck-{att_id2}")))
                                    .label(t(I18nKey::CheckLocalFiles, lang))
                                    .ghost()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        let app = recheck_app.clone();
                                        let att_id = recheck_att_id.clone();
                                        let lib_id = recheck_lib_id.clone();
                                        let reason_id = recheck_reason_id.clone();
                                        let this = recheck_this.clone();
                                        cx.spawn(async move |_, cx| {
                                            if let Err(error) = app
                                                .recheck_attachment_file_conflict(
                                                    &att_id, &lib_id, &reason_id,
                                                )
                                                .await
                                            {
                                                log::error!("重新检查文件冲突失败: {error}");
                                                if let Some(this) = this.upgrade() {
                                                    this.update(cx, |_, cx| {
                                                        show_notification(
                                                            NotificationType::Error,
                                                            format!("重新检查失败: {error}"),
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
    conflicts: Vec<SyncConflict>,
}

impl DatabaseSyncConflictDialog {
    fn new(app: Arc<MainApp>, conflicts: Vec<SyncConflict>) -> Self {
        Self { app, conflicts }
    }
}

impl Render for DatabaseSyncConflictDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let lang = self.app.current_language();
        let app = self.app.clone();
        let this = cx.entity().downgrade();
        v_flex()
            .id("database-sync-conflict-list")
            .w_full()
            .max_h(px(480.))
            .overflow_y_scroll()
            .gap_3()
            .children(self.conflicts.iter().map(|conflict| {
                let entity_type = conflict.entity_type.clone();
                let entity_id = conflict.entity_id.clone();
                let local_entity_type = entity_type.clone();
                let local_entity_id = entity_id.clone();
                let remote_app = app.clone();
                let local_app = app.clone();
                let remote_this = this.clone();
                let local_this = this.clone();
                let key = format!("{}-{}", conflict.entity_type, conflict.entity_id);
                // UI-001: 知情展示 — 可识别名称、时间、两侧关键字段
                let local_val: serde_json::Value =
                    serde_json::from_str(&conflict.local_record).unwrap_or_default();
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
                            _ => field.as_str(),
                        };
                        field_diff.push_str(&format!(
                            "{label}\n{}: {}\n{}: {}\n",
                            t(I18nKey::LocalData, lang),
                            conflict_display_value(local),
                            t(I18nKey::RemoteData, lang),
                            conflict_display_value(remote)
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
                    .child(div().mt_2().text_sm().child(SharedString::from(field_diff)))
                    .child(
                        h_flex()
                            .gap_2()
                            .mt_2()
                            .child(
                                Button::new(SharedString::from(format!("remote-{key}")))
                                    .label(t(I18nKey::UseRemoteDatabase, lang))
                                    .primary()
                                    .on_click(move |_, _, cx| {
                                        if let Err(error) = remote_app
                                            .choose_remote_database_conflict(
                                                &local_entity_type,
                                                &local_entity_id,
                                            )
                                        {
                                            log::error!("choose remote conflict failed: {error:#}");
                                            show_notification(
                                                NotificationType::Error,
                                                format!("使用远端失败: {error}"),
                                                cx,
                                            );
                                            // UI-001: 失败不得关闭窗口
                                            return;
                                        }
                                        if let Some(this) = remote_this.upgrade() {
                                            this.update(cx, |dialog, cx| {
                                                dialog.conflicts.retain(|entry| {
                                                    entry.entity_type != local_entity_type
                                                        || entry.entity_id != local_entity_id
                                                });
                                                cx.notify();
                                            });
                                        }
                                    }),
                            )
                            .child(
                                Button::new(SharedString::from(format!("local-{key}")))
                                    .label(t(I18nKey::LocalData, lang))
                                    .ghost()
                                    .on_click(move |_, _, cx| {
                                        if let Err(error) = local_app
                                            .keep_local_database_conflict(&entity_type, &entity_id)
                                        {
                                            log::error!("keep local conflict failed: {error:#}");
                                            show_notification(
                                                NotificationType::Error,
                                                format!("保留本地失败: {error}"),
                                                cx,
                                            );
                                            return;
                                        }
                                        if let Some(this) = local_this.upgrade() {
                                            this.update(cx, |dialog, cx| {
                                                dialog.conflicts.retain(|entry| {
                                                    entry.entity_type != entity_type
                                                        || entry.entity_id != entity_id
                                                });
                                                cx.notify();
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
    for field in ["attachments", "tags", "folder_ids"] {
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

fn conflict_display_value(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Null => "—".into(),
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
                    conflict_display_value(item)
                }
            })
            .collect::<Vec<_>>()
            .join("; "),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, value)| format!("{key}: {}", conflict_display_value(value)))
            .collect::<Vec<_>>()
            .join(", "),
        _ => value.to_string(),
    }
}
