use crate::ui::dialogs::sync_status::{sync_error_message, sync_error_text};
mod about;
mod ai_backends;
mod ai_chat;
mod general;
mod setup;
mod sync;
mod translation;

use crate::app_state::config::ConfigStore;
use components::IconName;
use components::muted_input;
use gpui::prelude::*;
use gpui::{
    App, AppContext, AsyncApp, Entity, EntityInputHandler, PathPromptOptions, SharedString, Window,
    WindowId, div, px,
};
use gpui_component::{
    ActiveTheme, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, InputState},
    label::Label,
    setting::{SettingItem, SettingPage, Settings},
    switch::Switch,
    v_flex,
};
use i18n::Language;
use log::info;
use models::config::AppConfig;
use services::app::MainApp;
use std::sync::Arc;
use translate;

/// 设置页面分类
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingsTab {
    General,
    Sync,
    AiBackends,
    Translation,
    AiChat,
    About,
}

/// 设置窗口视图
pub struct SettingsWindow {
    app: Arc<MainApp>,
    initial_config: AppConfig,
    saved_flag: Arc<std::sync::atomic::AtomicBool>,
    _close_subscription: Option<gpui::Subscription>,
    toast_overlay: Entity<crate::ui::components::ToastOverlay>,
    initial_tab: Option<SettingsTab>,
    pending_sync_setup: Option<setup::PendingSyncSetup>,
    webdav_password_draft: Arc<std::sync::RwLock<String>>,
    google_drive_refresh_token_draft: Arc<std::sync::RwLock<String>>,

    // Test results
    webdav_test_result: Option<Result<(), String>>,
    webdav_tested_config: Option<(models::config::WebDavConfig, String)>,
    db_test_result: Option<Result<(), String>>,
    db_tested_config: Option<models::config::DatabaseConfig>,

    // AI Backends state
    ai_entries: Vec<translate::AiBackendEntry>,
    ai_edit_target: Option<usize>,
    ai_adding_new: bool,
    ai_edit_name_input: Entity<InputState>,
    ai_edit_kind_value: SharedString,
    ai_edit_api_key_input: Entity<InputState>,
    ai_edit_api_base_input: Entity<InputState>,
    ai_edit_model_input: Entity<InputState>,
    ai_edit_context_window_input: Entity<InputState>,
    ai_edit_compression_strategy_value: SharedString,
    ai_edit_enable_thinking: bool,
}

// ─── Helpers ──────────────────────────────────────────────────────

fn config_str<F: Fn(&AppConfig) -> &String + Copy + 'static>(
    f: F,
) -> impl Fn(&App) -> SharedString + Copy {
    move |cx| f(&cx.global::<ConfigStore>().inner).clone().into()
}

fn set_config_str<F: Fn(&mut AppConfig) -> &mut String + Copy + 'static>(
    f: F,
) -> impl Fn(SharedString, &mut App) + Copy {
    move |v, cx| {
        cx.update_global::<ConfigStore, _>(|store, _| {
            *f(&mut store.inner) = v.into();
        });
    }
}

fn config_bool<F: Fn(&AppConfig) -> bool + Copy + 'static>(f: F) -> impl Fn(&App) -> bool + Copy {
    move |cx| f(&cx.global::<ConfigStore>().inner)
}

fn set_config_bool<F: Fn(&mut AppConfig) -> &mut bool + Copy + 'static>(
    f: F,
) -> impl Fn(bool, &mut App) + Copy {
    move |v, cx| {
        cx.update_global::<ConfigStore, _>(|store, _| {
            *f(&mut store.inner) = v;
        });
    }
}

fn lang(cx: &App) -> Language {
    cx.global::<ConfigStore>().current_language()
}

/// 带粗体标签的开关设置项（与通用选项页样式一致）
fn switch_setting_item(
    id: &'static str,
    label: impl Fn(Language) -> SharedString + Copy + 'static,
    get: impl Fn(&App) -> bool + Copy + 'static,
    set: impl Fn(bool, &mut App) + Copy + 'static,
) -> SettingItem {
    SettingItem::render(move |_, _, cx| {
        let l = lang(cx);
        let checked = get(cx);
        h_flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(label(l)),
            )
            .child(
                Switch::new(id)
                    .checked(checked)
                    .on_click(move |v: &bool, _, cx| set(*v, cx)),
            )
            .into_any_element()
    })
}

/// Render a path picker: input + browse button + async file dialog
#[allow(clippy::too_many_arguments)]
fn path_picker_element(
    id: &'static str,
    get: impl Fn(&App) -> SharedString + 'static,
    set: impl Fn(SharedString, &mut App) + 'static,
    browse_label: SharedString,
    prompt: SharedString,
    title: &'static str,
    desc: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let key = SharedString::from(format!("path-{id}"));

    struct PickerState {
        input: Entity<InputState>,
        _sub: gpui::Subscription,
    }

    let state_entity = window.use_keyed_state::<PickerState>(key, cx, |w, cx| {
        let initial = get(cx);
        let input = cx.new(|cx| InputState::new(w, cx).default_value(initial));
        let _sub = cx.subscribe(&input, move |_, emitter, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                let v = emitter.read(cx).value();
                set(v, cx);
            }
        });
        PickerState { input, _sub }
    });

    let theme = cx.theme();
    let state = state_entity.read(cx);

    v_flex()
        .gap_1()
        .child(
            Label::new(title)
                .text_sm()
                .font_weight(gpui::FontWeight::BOLD),
        )
        .when(!desc.is_empty(), |this| {
            this.child(
                Label::new(desc)
                    .text_xs()
                    .text_color(theme.muted_foreground),
            )
        })
        .child(
            h_flex()
                .gap_2()
                .child(muted_input(&state.input, theme).flex_grow(1.0))
                .child(
                    Button::new(SharedString::from(format!("browse-{id}")))
                        .icon(IconName::FolderSelect)
                        .tooltip(browse_label)
                        .on_click({
                            let input = state.input.clone();
                            let prompt_str = prompt.clone();
                            move |_, window, cx| {
                                let handle = window.window_handle();
                                let receiver = cx.prompt_for_paths(PathPromptOptions {
                                    files: true,
                                    directories: true,
                                    multiple: false,
                                    prompt: Some(prompt_str.clone()),
                                });
                                let input = input.clone();
                                cx.spawn(move |cx: &mut AsyncApp| {
                                    let mut cx = cx.clone();
                                    async move {
                                        if let Ok(Ok(Some(paths))) = receiver.await
                                            && let Some(path) = paths.first()
                                        {
                                            let path_str = path.to_string_lossy().to_string();
                                            let _ = cx.update_window(handle, |_, window, cx| {
                                                input.update(cx, |state, cx| {
                                                    let len = state.text().len();
                                                    state.replace_text_in_range(
                                                        Some(0..len),
                                                        &path_str,
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            });
                                        }
                                    }
                                })
                                .detach();
                            }
                        }),
                ),
        )
}

// ─── SettingsWindow ───────────────────────────────────────────────

impl SettingsWindow {
    pub fn new(
        app: Arc<MainApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
        initial_tab: Option<SettingsTab>,
    ) -> Self {
        let config = cx.global::<ConfigStore>().inner.clone();
        let initial_local_state = app.local_state.read().unwrap().clone();
        let saved_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let settings_window_id = window.window_handle().window_id();

        let close_subscription = Some(cx.on_window_closed({
            let app = app.clone();
            let initial_config = config.clone();
            let saved_flag = saved_flag.clone();
            move |cx: &mut App, closed_window_id: WindowId| {
                if closed_window_id != settings_window_id {
                    return;
                }
                // 只有在未主动保存/取消的情况下才恢复（窗口被强制关闭）
                if !saved_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    cx.set_global(ConfigStore {
                        inner: initial_config.clone(),
                    });
                    app.preview_translation_engine(&initial_config.translation.engine);
                    app.clear_language_preview();
                }
            }
        }));

        let ai_entries: Vec<translate::AiBackendEntry> = initial_local_state
            .translation_keys
            .get("ai.entries")
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();

        let ai_edit_name_input = cx.new(|cx| InputState::new(window, cx));
        let ai_edit_api_key_input = cx.new(|cx| InputState::new(window, cx).masked(true));
        let ai_edit_api_base_input = cx.new(|cx| InputState::new(window, cx));
        let ai_edit_model_input = cx.new(|cx| InputState::new(window, cx));
        let ai_edit_context_window_input = cx.new(|cx| InputState::new(window, cx));

        Self {
            app,
            initial_config: config,
            saved_flag,
            _close_subscription: close_subscription,
            toast_overlay: cx.new(|cx| crate::ui::components::ToastOverlay::new(window, cx)),
            initial_tab,
            pending_sync_setup: None,
            webdav_password_draft: Arc::new(std::sync::RwLock::new(
                initial_local_state.webdav_password,
            )),
            google_drive_refresh_token_draft: Arc::new(std::sync::RwLock::new(
                initial_local_state.google_drive_refresh_token,
            )),

            webdav_test_result: None,
            webdav_tested_config: None,
            db_test_result: None,
            db_tested_config: None,

            ai_entries,
            ai_edit_target: None,
            ai_adding_new: false,
            ai_edit_name_input,
            ai_edit_kind_value: "openai".into(),
            ai_edit_api_key_input,
            ai_edit_api_base_input,
            ai_edit_model_input,
            ai_edit_context_window_input,
            ai_edit_compression_strategy_value: "none".into(),
            ai_edit_enable_thinking: false,
        }
    }

    fn handle_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_sync_setup.is_some() {
            return;
        }
        info!("设置窗口: 开始保存配置");
        let new_config = cx.global::<ConfigStore>().inner.clone();

        let mut new_local_state = self.app.local_state.read().unwrap().clone();
        new_local_state.translation_keys.insert(
            "ai.entries".to_string(),
            serde_json::to_string(&self.ai_entries).unwrap_or_default(),
        );
        let webdav_password = self.webdav_password_draft.read().unwrap().clone();
        let webdav_changed = self.initial_config.webdav != new_config.webdav
            || new_local_state.webdav_password != webdav_password;
        new_local_state.webdav_password = webdav_password;
        let google_drive_refresh_token = self
            .google_drive_refresh_token_draft
            .read()
            .unwrap()
            .clone();
        let google_drive_changed = self.initial_config.google_drive != new_config.google_drive
            || new_local_state.google_drive_refresh_token != google_drive_refresh_token;
        new_local_state.google_drive_refresh_token = google_drive_refresh_token;

        if new_config.database.use_remote
            && self.initial_config.database != new_config.database
            && self.db_tested_config.as_ref() != Some(&new_config.database)
        {
            crate::ui::notification::show_notification(
                crate::ui::notification::NotificationType::Warning,
                i18n::t(
                    i18n::I18nKey::SyncTestDatabaseFirst,
                    self.app.current_language(),
                ),
                cx,
            );
            return;
        }
        if new_config.webdav.enabled
            && webdav_changed
            && self.webdav_tested_config.as_ref()
                != Some(&(
                    new_config.webdav.clone(),
                    new_local_state.webdav_password.clone(),
                ))
        {
            crate::ui::notification::show_notification(
                crate::ui::notification::NotificationType::Warning,
                i18n::t(
                    i18n::I18nKey::SyncTestWebDavFirst,
                    self.app.current_language(),
                ),
                cx,
            );
            return;
        }
        if new_config.google_drive.enabled
            && google_drive_changed
            && (!new_config.google_drive.authorized
                || new_local_state.google_drive_refresh_token.is_empty())
        {
            crate::ui::notification::show_notification(
                crate::ui::notification::NotificationType::Warning,
                i18n::t(
                    i18n::I18nKey::SyncAuthorizeDriveFirst,
                    self.app.current_language(),
                ),
                cx,
            );
            return;
        }

        let requirements = self
            .app
            .database_setup_for_settings(&new_config)
            .and_then(|database| {
                self.app
                    .webdav_setup_for_settings(&new_config)
                    .map(|webdav| (database, webdav))
            });
        match requirements {
            Ok((database, webdav)) if database.is_some() || webdav => {
                self.pending_sync_setup = Some(setup::PendingSyncSetup {
                    config: new_config,
                    local_state: new_local_state,
                    database,
                    database_direction: None,
                    webdav_required: webdav,
                    error: None,
                });
                self.open_sync_confirmation(window, cx);
            }
            Ok(_) => self.commit_settings(new_config, new_local_state, None, None, window, cx),
            Err(error) => crate::ui::notification::show_notification(
                crate::ui::notification::NotificationType::Error,
                sync_error_message(&error, self.app.current_language()),
                cx,
            ),
        }
    }

    fn commit_settings(
        &mut self,
        new_config: AppConfig,
        new_local_state: models::local_state::AppUiState,
        database_setup: Option<(
            services::database_sync::DatabaseSyncTarget,
            services::database_sync::DatabaseSetupDirection,
        )>,
        webdav_setup: Option<models::file_sync::WebDavSetupDirection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let completion = match self.app.commit_settings_config(
            new_config.clone(),
            new_local_state,
            database_setup,
            webdav_setup,
        ) {
            Ok(completion) => completion,
            Err(error) => {
                if let Some(pending) = self.pending_sync_setup.as_mut() {
                    pending.error =
                        Some(sync_error_message(&error, self.app.current_language()).to_string());
                }
                crate::ui::notification::show_notification(
                    crate::ui::notification::NotificationType::Error,
                    sync_error_message(&error, self.app.current_language()),
                    cx,
                );
                cx.notify();
                return;
            }
        };
        // 持久化已提交：此后强制关闭窗口不能把全局预览退回旧目标。
        cx.set_global(ConfigStore { inner: new_config });
        self.saved_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.app.clear_language_preview();
        self.app.notify_ui_changed();
        if let Some(completion) = completion {
            crate::ui::notification::show_notification(
                crate::ui::notification::NotificationType::Info,
                i18n::t(
                    i18n::I18nKey::SyncTargetSwitchInProgress,
                    self.app.current_language(),
                )
                .to_string(),
                cx,
            );
            // 结果通知不依赖设置窗口的生命周期，关闭窗口不取消后台切换。
            let app = self.app.clone();
            cx.spawn(async move |_, cx| {
                let result = completion
                    .await
                    .unwrap_or(Err(services::sync::SyncError::SetupInterrupted));
                cx.update(|cx| {
                    use crate::ui::notification::{NotificationType, show_notification};
                    match result {
                        Ok(()) => show_notification(
                            NotificationType::Success,
                            i18n::t(i18n::I18nKey::SyncSetupComplete, app.current_language()),
                            cx,
                        ),
                        Err(services::sync::SyncError::FileSyncIncomplete) => {}
                        Err(error) => show_notification(
                            NotificationType::Error,
                            sync_error_text(error, app.current_language()),
                            cx,
                        ),
                    }
                });
            })
            .detach();
        }
        self.pending_sync_setup = None;
        info!("设置窗口: 配置已保存");
        window.close_dialog(cx);
        window.remove_window();
    }

    fn handle_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_sync_setup.is_some() {
            window.dispatch_action(Box::new(gpui_component::dialog::Cancel), cx);
            return;
        }
        info!("设置窗口: 取消并还原配置");
        self.saved_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        cx.set_global(ConfigStore {
            inner: self.initial_config.clone(),
        });
        self.app
            .preview_translation_engine(&self.initial_config.translation.engine);
        self.app.clear_language_preview();
        window.remove_window();
    }

    fn pages(&self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<SettingPage> {
        let app = self.app.clone();

        vec![
            self.general_page(app.clone(), cx),
            self.sync_page(app.clone(), cx),
            self.ai_backends_page(app.clone(), cx),
            self.translation_page(app.clone(), cx),
            self.ai_chat_page(app.clone(), cx),
            self.about_page(cx),
        ]
    }
}

impl gpui::Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pages = self.pages(window, cx);

        let default_ix = self
            .initial_tab
            .map(|t| match t {
                SettingsTab::General => 0,
                SettingsTab::Sync => 1,
                SettingsTab::AiBackends => 2,
                SettingsTab::Translation => 3,
                SettingsTab::AiChat => 4,
                SettingsTab::About => 5,
            })
            .unwrap_or(0);

        let weak = cx.entity().downgrade();
        let sidebar_w = px(200.0);
        let theme = cx.theme().clone();

        let settings = Settings::new("app-settings")
            .sidebar_width(sidebar_w)
            .default_selected_index(gpui_component::setting::SelectIndex {
                page_ix: default_ix,
                group_ix: None,
            })
            .pages(pages);

        let content = div().size_full().child(settings);

        // --- 沉浸式拖拽层（透明覆盖，不占布局空间）---
        let drag_overlay = components::add_drag_behavior(
            div()
                .id("settings-drag-overlay")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(40.0)),
            window,
            cx,
        );

        div()
            .relative()
            .size_full()
            .bg(theme.background)
            .child(content)
            .child(drag_overlay)
            .child(
                h_flex()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w(sidebar_w)
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .child(
                        Button::new("cancel-settings")
                            .ghost()
                            .flex_1()
                            .small()
                            .icon(IconName::Close)
                            .on_click({
                                let weak = weak.clone();
                                move |_, window, cx| {
                                    if let Some(mw) = weak.upgrade() {
                                        mw.update(cx, |this, cx| this.handle_cancel(window, cx));
                                    }
                                }
                            }),
                    )
                    .child(
                        Button::new("save-settings")
                            .primary()
                            .flex_1()
                            .small()
                            .icon(IconName::Check)
                            .on_click({
                                let weak = weak.clone();
                                move |_, window, cx| {
                                    if let Some(mw) = weak.upgrade() {
                                        mw.update(cx, |this, cx| this.handle_save(window, cx));
                                    }
                                }
                            }),
                    ),
            )
            .child(self.toast_overlay.clone())
            .children(gpui_component::Root::render_dialog_layer(window, cx))
            .into_any_element()
    }
}
