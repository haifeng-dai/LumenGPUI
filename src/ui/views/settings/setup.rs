use super::SettingsWindow;
use crate::ui::dialogs::sync_setup::{SyncSetupTarget, sync_setup_content, sync_setup_dialog};
use crate::ui::notification::{NotificationType, show_notification};
use gpui::prelude::*;
use gpui::{AnyElement, Window, div};
use gpui_component::{WindowExt, v_flex};
use models::file_sync::WebDavSetupDirection;
use models::{AppConfig, AppUiState};
use services::database_sync::{DatabaseSetupDirection, DatabaseSyncTarget};

/// 两个目标同时变更时依次确认，全部确认后才提交配置。
pub(super) struct PendingSyncSetup {
    pub config: AppConfig,
    pub local_state: AppUiState,
    pub database: Option<DatabaseSyncTarget>,
    pub database_direction: Option<DatabaseSetupDirection>,
    pub webdav_required: bool,
    pub error: Option<String>,
}

impl SettingsWindow {
    pub(super) fn open_sync_confirmation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let content_settings = settings.clone();
            let cancel_settings = settings.clone();
            sync_setup_dialog(dialog)
                .on_cancel(move |_, _, cx| {
                    if let Some(settings) = cancel_settings.upgrade() {
                        settings.update(cx, |this, cx| this.cancel_sync_direction(cx));
                    }
                    true
                })
                .content(move |content, _, cx| {
                    if let Some(settings) = content_settings.upgrade() {
                        content.child(
                            settings
                                .update(cx, |this, cx| this.render_sync_confirmation_content(cx)),
                        )
                    } else {
                        content
                    }
                })
        });
        cx.notify();
    }

    fn confirm_sync_direction(
        &mut self,
        use_local: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.pending_sync_setup.as_mut() else {
            return;
        };
        if pending.error.is_some() {
            return;
        }
        let current = &cx.global::<crate::app_state::config::ConfigStore>().inner;
        if current.database != pending.config.database
            || current.webdav != pending.config.webdav
            || current.google_drive != pending.config.google_drive
        {
            self.cancel_sync_direction(cx);
            window.close_dialog(cx);
            show_notification(
                NotificationType::Warning,
                i18n::t(
                    i18n::I18nKey::SyncTargetChanged,
                    self.app.current_language(),
                ),
                cx,
            );
            return;
        }
        let mut webdav_direction = None;
        if pending.database.is_some() && pending.database_direction.is_none() {
            pending.database_direction = Some(if use_local {
                DatabaseSetupDirection::UseLocal
            } else {
                DatabaseSetupDirection::UseRemote
            });
            if pending.webdav_required {
                cx.notify();
                return;
            }
        } else if pending.webdav_required {
            webdav_direction = Some(if use_local {
                WebDavSetupDirection::UseLocal
            } else {
                WebDavSetupDirection::UseRemote
            });
        }
        let database_setup = pending.database.clone().zip(pending.database_direction);
        let config = current.clone();
        // 等待期间其他窗口仍可能更新阅读状态，只合入设置草稿。
        let mut local_state = self.app.local_state.read().unwrap().clone();
        local_state.webdav_password = pending.local_state.webdav_password.clone();
        local_state.google_drive_refresh_token =
            pending.local_state.google_drive_refresh_token.clone();
        if let Some(entries) = pending.local_state.translation_keys.get("ai.entries") {
            local_state
                .translation_keys
                .insert("ai.entries".into(), entries.clone());
        }
        self.commit_settings(
            config,
            local_state,
            database_setup,
            webdav_direction,
            window,
            cx,
        );
    }

    fn cancel_sync_direction(&mut self, cx: &mut Context<Self>) {
        // 尚未提交：关闭确认框只返回设置草稿。
        self.pending_sync_setup = None;
        cx.notify();
    }

    /// 作为 Dialog 的内容渲染，设置页面本身保持原样。
    fn render_sync_confirmation_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = self.pending_sync_setup.as_ref() else {
            return div().into_any_element();
        };
        let database_step = pending.database.is_some()
            && (pending.database_direction.is_none() || !pending.webdav_required);
        let target = if database_step {
            SyncSetupTarget::Database(pending.database.as_ref().unwrap().label.clone())
        } else {
            SyncSetupTarget::WebDav(format!(
                "{} / {}",
                pending.config.webdav.endpoint, pending.config.webdav.remote_path
            ))
        };
        let settings = cx.entity().downgrade();
        let total = usize::from(pending.database.is_some()) + usize::from(pending.webdav_required);
        let step = if database_step || pending.database.is_none() {
            1
        } else {
            2
        };
        let content = sync_setup_content(
            target,
            pending.error.clone(),
            None,
            self.app.current_language(),
            move |use_local, window, cx| {
                if let Some(settings) = settings.upgrade() {
                    settings.update(cx, |this, cx| {
                        this.confirm_sync_direction(use_local, window, cx);
                    });
                }
            },
            cx,
        );
        v_flex()
            .gap_2()
            .when(total > 1, |view| {
                view.child(div().text_sm().child(format!("{step} / {total}")))
            })
            .child(content)
            .into_any_element()
    }
}
