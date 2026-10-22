use super::SettingsWindow;
use crate::ui::notification::{NotificationType, show_notification};
use components::{IconName, add_drag_behavior};
use gpui::prelude::*;
use gpui::{AnyElement, FontWeight, Window, div, px, rems};
use gpui_component::{
    ActiveTheme, Disableable, Icon,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, t};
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
    pub busy: bool,
    pub committed: bool,
    pub error: Option<String>,
}

impl SettingsWindow {
    fn confirm_sync_direction(
        &mut self,
        use_local: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.pending_sync_setup.as_mut() else {
            return;
        };
        if pending.busy || pending.committed {
            return;
        }
        let current = &cx.global::<crate::app_state::config::ConfigStore>().inner;
        if current.database != pending.config.database
            || current.webdav != pending.config.webdav
            || current.google_drive != pending.config.google_drive
            || current.sync_enabled != pending.config.sync_enabled
        {
            self.pending_sync_setup = None;
            show_notification(
                NotificationType::Warning,
                "设置已变化，请重新保存并确认",
                cx,
            );
            cx.notify();
            return;
        }
        let mut webdav_direction = None;
        if pending.database.is_some()
            && (pending.database_direction.is_none() || !pending.webdav_required)
        {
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

    fn cancel_sync_direction(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_sync_setup.as_ref() else {
            return;
        };
        if pending.busy {
            return;
        }
        if pending.committed {
            self.handle_cancel(window, cx);
        } else {
            self.pending_sync_setup = None;
            cx.notify();
        }
    }

    /// 使用现有设置 modal 展示确认，避免嵌套原生弹窗。
    pub(super) fn render_sync_confirmation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pending = self.pending_sync_setup.as_ref().unwrap();
        let database_step = pending.database.is_some()
            && (pending.database_direction.is_none() || !pending.webdav_required);
        let target = if database_step {
            pending.database.as_ref().unwrap().label.clone()
        } else if pending.webdav_required {
            format!(
                "{} / {}",
                pending.config.webdav.endpoint, pending.config.webdav.remote_path
            )
        } else {
            pending.database.as_ref().unwrap().label.clone()
        };
        let busy = pending.busy;
        let committed = pending.committed;
        let error = pending.error.clone();
        let lang = self.app.current_language();
        let theme = cx.theme().clone();
        let title = if database_step || !pending.webdav_required {
            I18nKey::DatabaseSyncNeedsSetup
        } else {
            I18nKey::WebDavSwitchTitle
        };
        let description = if busy {
            if pending.webdav_required {
                I18nKey::WebDavSwitchInProgress
            } else {
                I18nKey::DatabaseSyncInProgress
            }
        } else if committed {
            title
        } else if database_step {
            I18nKey::DatabaseSyncSetupDescription
        } else {
            I18nKey::WebDavSwitchDescription
        };
        v_flex()
            .size_full()
            .relative()
            .bg(theme.background)
            .child(add_drag_behavior(
                div()
                    .id("settings-sync-drag")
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
                    Button::new("settings-sync-close")
                        .ghost()
                        .disabled(busy)
                        .child(Icon::new(IconName::Close).size(rems(0.75)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.cancel_sync_direction(window, cx)
                        })),
                ),
            )
            .child(
                v_flex()
                    .p_6()
                    .gap_4()
                    .child(div().font_weight(FontWeight::BOLD).child(t(title, lang)))
                    .child(div().text_sm().child(target))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(t(description, lang)),
                    )
                    .when_some(error, |el, error| {
                        el.child(div().text_sm().text_color(theme.danger).child(error))
                    })
                    .child(
                        h_flex()
                            .flex_wrap()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("settings-sync-cancel")
                                    .label(t(
                                        if committed {
                                            I18nKey::Close
                                        } else {
                                            I18nKey::Cancel
                                        },
                                        lang,
                                    ))
                                    .ghost()
                                    .disabled(busy)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_sync_direction(window, cx)
                                    })),
                            )
                            .when(!committed, |el| {
                                el.child(
                                    Button::new("settings-sync-local")
                                        .label(t(
                                            if database_step {
                                                I18nKey::DatabaseSyncUseLocal
                                            } else {
                                                I18nKey::WebDavSwitchUseLocal
                                            },
                                            lang,
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_sync_direction(true, window, cx)
                                        })),
                                )
                                .child(
                                    Button::new("settings-sync-remote")
                                        .label(t(
                                            if database_step {
                                                I18nKey::DatabaseSyncUseRemote
                                            } else {
                                                I18nKey::WebDavSwitchUseRemote
                                            },
                                            lang,
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_sync_direction(false, window, cx)
                                        })),
                                )
                            }),
                    ),
            )
            .child(self.toast_overlay.clone())
            .into_any_element()
    }
}
