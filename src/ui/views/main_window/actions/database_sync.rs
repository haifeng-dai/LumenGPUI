use crate::ui::notification::{NotificationType, show_notification};
use components::{IconName, add_drag_behavior};
use gpui::prelude::*;
use gpui::{FontWeight, SharedString, Window, div, px, rems, size};
use gpui_component::{
    ActiveTheme, Disableable, Icon,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, t};
use models::sync::{DatabaseSyncSummary, SyncConflict};
use services::{
    app::MainApp,
    database_sync::{DatabaseSetupDirection, DatabaseSyncTarget},
    sync::DatabaseSyncStatus,
};
use std::sync::Arc;

impl super::super::MainWindow {
    pub(crate) fn open_database_sync_action(
        &mut self,
        status: DatabaseSyncStatus,
        cx: &mut Context<Self>,
    ) {
        match status {
            DatabaseSyncStatus::NeedsSetup => self.open_database_setup(cx),
            DatabaseSyncStatus::Conflict => self.open_database_sync_conflicts(cx),
            DatabaseSyncStatus::PartialFailure
            | DatabaseSyncStatus::PendingLocalChanges
            | DatabaseSyncStatus::RemoteVersionRegression => self.open_database_sync_summary(cx),
            DatabaseSyncStatus::Idle | DatabaseSyncStatus::Error(_) => {
                let app = self.app.clone();
                crate::RUNTIME.spawn(async move { app.sync_service.force_sync().await });
            }
            DatabaseSyncStatus::Syncing => {}
        }
    }

    fn open_database_setup(&mut self, cx: &mut Context<Self>) {
        let target = match self.app.database_sync_target() {
            Ok(target) => target,
            Err(error) => {
                show_notification(NotificationType::Error, error.to_string(), cx);
                return;
            }
        };
        let app = self.app.clone();
        self.open_modal_window(size(px(640.), px(430.)), cx, move |_window, _cx| {
            DatabaseSetupDialog {
                app,
                target,
                error: None,
                busy: false,
                completed: false,
            }
        });
    }

    fn open_database_sync_conflicts(&mut self, cx: &mut Context<Self>) {
        let Ok(conflicts) = self.app.list_database_sync_conflicts() else {
            return;
        };
        let app = self.app.clone();
        self.open_modal_window(size(px(700.), px(560.)), cx, move |_window, _cx| {
            DatabaseSyncConflictDialog::new(app, conflicts)
        });
    }

    fn open_database_sync_summary(&mut self, cx: &mut Context<Self>) {
        let summary = self.app.database_sync_summary().ok().flatten();
        let app = self.app.clone();
        self.open_modal_window(size(px(520.), px(300.)), cx, move |_window, _cx| {
            DatabaseSyncSummaryDialog::new(app, summary)
        });
    }

    /// UI-002 / OBS-001: 打开文件冲突列表
    pub(crate) fn open_file_sync_conflicts(&mut self, cx: &mut Context<Self>) {
        let conflicts = self
            .app
            .list_attachment_file_conflicts()
            .unwrap_or_default();
        let app = self.app.clone();
        self.open_modal_window(size(px(700.), px(480.)), cx, move |_window, _cx| {
            FileSyncConflictDialog::new(app, conflicts)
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let lang = self.app.current_language();
        let app = self.app.clone();
        let this = cx.entity().downgrade();
        v_flex()
            .size_full()
            .relative()
            .child(add_drag_behavior(
                div()
                    .id("file-sync-conflict-drag")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(40.0)),
                window,
                cx,
            ))
            .child(
                h_flex().h(rems(2.5)).justify_end().px_4().child(
                    Button::new("file-conflict-close")
                        .ghost()
                        .child(Icon::new(IconName::Close).size(rems(0.75)))
                        .occlude()
                        .on_click(|_, window, _| window.remove_window()),
                ),
            )
            .p_5()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(t(I18nKey::FileSyncNeedsAttention, lang)),
            )
            .children(self.conflicts.iter().map(|c| {
                let short_id = if c.attachment_id.len() > 8 {
                    format!("{}…", &c.attachment_id[..8])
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
                                                    let _ = this.update(cx, |_, cx| {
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
                                                let _ = this.update(cx, |dialog, cx| {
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
                                                    let _ = this.update(cx, |_, cx| {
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
                                                let _ = this.update(cx, |dialog, cx| {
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
                                                    let _ = this.update(cx, |_, cx| {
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
                                                let _ = this.update(cx, |dialog, cx| {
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
                        .on_click(|_, window, _| window.remove_window()),
                ),
            )
    }
}

struct DatabaseSetupDialog {
    app: Arc<MainApp>,
    target: DatabaseSyncTarget,
    error: Option<String>,
    busy: bool,
    completed: bool,
}

impl DatabaseSetupDialog {
    fn confirm(&mut self, direction: DatabaseSetupDirection, cx: &mut Context<Self>) {
        if self.busy || self.completed {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let app = self.app.clone();
        let target = self.target.clone();
        cx.spawn(async move |this, cx| {
            let result = app.confirm_database_setup(target, direction).await;
            let _ = this.update(cx, |dialog, cx| {
                dialog.busy = false;
                match result {
                    Ok(()) => dialog.completed = true,
                    Err(error) => dialog.error = Some(error.to_string()),
                }
                cx.notify();
            });
            anyhow::Ok(())
        })
        .detach();
    }
}

impl Render for DatabaseSetupDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let lang = self.app.current_language();
        let message = if self.completed {
            I18nKey::DatabaseSyncSetupComplete
        } else if self.busy {
            I18nKey::DatabaseSyncInProgress
        } else {
            I18nKey::DatabaseSyncSetupDescription
        };
        v_flex()
            .size_full()
            .relative()
            .child(add_drag_behavior(
                div()
                    .id("database-setup-drag")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(40.)),
                window,
                cx,
            ))
            .child(
                h_flex().h(rems(2.5)).justify_end().px_4().child(
                    Button::new("database-setup-close")
                        .ghost()
                        .disabled(self.busy)
                        .child(Icon::new(IconName::Close).size(rems(0.75)))
                        .occlude()
                        .on_click(|_, window, _| window.remove_window()),
                ),
            )
            .p_6()
            .gap_4()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(t(I18nKey::DatabaseSyncNeedsSetup, lang)),
            )
            .child(div().text_sm().child(self.target.label.clone()))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(t(message, lang)),
            )
            .when_some(self.error.clone(), |el, error| {
                el.child(div().text_sm().text_color(theme.danger).child(error))
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("database-setup-cancel")
                            .label(t(I18nKey::Cancel, lang))
                            .ghost()
                            .disabled(self.busy)
                            .on_click(|_, window, _| window.remove_window()),
                    )
                    .when(!self.completed, |el| {
                        el.child(
                            Button::new("database-setup-local")
                                .label(t(I18nKey::DatabaseSyncUseLocal, lang))
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm(DatabaseSetupDirection::UseLocal, cx)
                                })),
                        )
                        .child(
                            Button::new("database-setup-remote")
                                .label(t(I18nKey::DatabaseSyncUseRemote, lang))
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm(DatabaseSetupDirection::UseRemote, cx)
                                })),
                        )
                    }),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let lang = self.app.current_language();
        let app = self.app.clone();
        let this = cx.entity().downgrade();
        v_flex()
            .size_full()
            .relative()
            .child(add_drag_behavior(
                div()
                    .id("database-sync-conflict-drag-overlay")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(40.0)),
                window,
                cx,
            ))
            .child(
                h_flex().h(rems(2.5)).justify_end().px_4().child(
                    Button::new("database-sync-conflict-close")
                        .ghost()
                        .child(Icon::new(IconName::Close).size(rems(0.75)))
                        .occlude()
                        .on_click(|_, window, _| window.remove_window()),
                ),
            )
            .p_5()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(t(I18nKey::DatabaseSyncConflict, lang)),
            )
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
                            format!("{}…", &entity_id[..12])
                        } else {
                            entity_id.clone()
                        }
                    });
                let mut field_diff = String::new();
                if let (Some(lo), Some(ro)) = (local_val.as_object(), remote_val.as_object()) {
                    for k in ["title", "name", "year", "doi", "content", "color"] {
                        if let (Some(lv), Some(rv)) = (lo.get(k), ro.get(k)) {
                            if lv != rv {
                                field_diff.push_str(&format!("{k}: 本地 {lv} / 远端 {rv}\n"));
                            }
                        }
                    }
                }
                if field_diff.is_empty() {
                    field_diff = format!("本地 {local_val}\n远端 {remote_val}");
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
                                    .on_click(move |_, window, cx| {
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
                                            let _ = this.update(cx, |dialog, cx| {
                                                dialog.conflicts = dialog
                                                    .app
                                                    .list_database_sync_conflicts()
                                                    .unwrap_or_default();
                                                cx.notify();
                                            });
                                        }
                                        window.remove_window();
                                    }),
                            )
                            .child(
                                Button::new(SharedString::from(format!("local-{key}")))
                                    .label(t(I18nKey::LocalData, lang))
                                    .ghost()
                                    .on_click(move |_, window, cx| {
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
                                            let _ = this.update(cx, |dialog, cx| {
                                                dialog.conflicts = dialog
                                                    .app
                                                    .list_database_sync_conflicts()
                                                    .unwrap_or_default();
                                                cx.notify();
                                            });
                                        }
                                        window.remove_window();
                                    }),
                            ),
                    )
            }))
            .child(
                Button::new("database-sync-conflicts-close")
                    .label(t(I18nKey::Cancel, lang))
                    .ghost()
                    .on_click(|_, window, _| window.remove_window()),
            )
    }
}

struct DatabaseSyncSummaryDialog {
    app: Arc<MainApp>,
    summary: Option<DatabaseSyncSummary>,
}

impl DatabaseSyncSummaryDialog {
    fn new(app: Arc<MainApp>, summary: Option<DatabaseSyncSummary>) -> Self {
        Self { app, summary }
    }
}

impl Render for DatabaseSyncSummaryDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.app.current_language();
        let summary = self.summary.clone().unwrap_or_default();
        let app = self.app.clone();
        v_flex()
            .size_full()
            .relative()
            .child(add_drag_behavior(
                div()
                    .id("database-sync-summary-drag-overlay")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(40.0)),
                window,
                cx,
            ))
            .child(
                h_flex().h(rems(2.5)).justify_end().px_4().child(
                    Button::new("database-sync-summary-close-icon")
                        .ghost()
                        .child(Icon::new(IconName::Close).size(rems(0.75)))
                        .occlude()
                        .on_click(|_, window, _| window.remove_window()),
                ),
            )
            .p_6()
            .gap_3()
            .child(div().font_weight(FontWeight::BOLD).child(
                if summary.version_regressions > 0 && summary.failures == 0 {
                    t(I18nKey::DatabaseSyncRemoteVersionRegression, lang)
                } else if summary.superseded > 0 && summary.failures == 0 {
                    t(I18nKey::DatabaseSyncPendingLocalChanges, lang)
                } else {
                    t(I18nKey::DatabaseSyncPartialFailure, lang)
                },
            ))
            .child(
                v_flex()
                    .gap_1()
                    .child(format!(
                        "{}: {}",
                        t(I18nKey::DatabaseSyncUploaded, lang),
                        summary.uploaded
                    ))
                    .child(format!(
                        "{}: {}",
                        t(I18nKey::DatabaseSyncDownloaded, lang),
                        summary.downloaded
                    ))
                    .child(format!(
                        "{}: {}",
                        t(I18nKey::DatabaseSyncConflictsCount, lang),
                        summary.conflicts
                    ))
                    .child(format!(
                        "{}: {}",
                        t(I18nKey::DatabaseSyncFailuresCount, lang),
                        summary.failures
                    ))
                    .child(format!(
                        "{}: {}",
                        t(I18nKey::DatabaseSyncPendingCount, lang),
                        summary.superseded
                    ))
                    .child(format!(
                        "{}: {}",
                        t(I18nKey::DatabaseSyncVersionRegressionsCount, lang),
                        summary.version_regressions
                    )),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("database-sync-summary-close")
                            .label(t(I18nKey::Cancel, lang))
                            .ghost()
                            .on_click(|_, window, _| window.remove_window()),
                    )
                    .child(
                        Button::new("database-sync-summary-retry")
                            .label(t(I18nKey::Retry, lang))
                            .primary()
                            .on_click(move |_, window, _| {
                                let app = app.clone();
                                crate::RUNTIME
                                    .spawn(async move { app.sync_service.force_sync().await });
                                window.remove_window();
                            }),
                    ),
            )
    }
}
