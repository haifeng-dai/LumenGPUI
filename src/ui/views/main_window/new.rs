use crate::app_state::config::ConfigStore;
use crate::app_state::data::{DataStore, DataStoreEvent};
use crate::app_state::ui::UiState;
use crate::ui::notification::{NotificationType, show_notification};
use crate::ui::views::main_window::actions::attachment_open_notice_kind;
use crate::ui::{
    apply_theme,
    components::ToastOverlay,
    views::{
        literature::{LiteratureDetailView, LiteratureListView, LiteraturePanel},
        subscription::{SubscriptionDetailView, SubscriptionListView, SubscriptionPanel},
        toolbar::ToolbarView,
    },
};
use gpui::{AppContext, Entity, KeyBinding, ReadGlobal, Window, px};
use i18n::{I18nKey, t};
use services::notify::RefreshMsg;
use services::{app::MainApp, sync::FileSyncStatus};
use std::sync::Arc;

use super::*;

impl super::MainWindow {
    fn notify_attachment_sync_errors(&mut self, cx: &mut Context<Self>) {
        // 把后台同步错误桥接为 Toast 弹窗（带去重，避免 UiChanged 反复广播时重复弹）
        let attach = self.app.sync_state.lock().unwrap().file_sync_status.clone();
        if matches!(attach, FileSyncStatus::Syncing) {
            self.last_attach_error = None;
            return;
        }
        let summary = self.app.file_sync_summary();
        let has_details = matches!(&summary, Ok(Some(summary)) if summary.state == attach && !summary.problems.is_empty());
        let notice = match attach {
            FileSyncStatus::Error(kind) => Some((
                kind.category(),
                crate::ui::dialogs::sync_status::file_error_text(kind, self.app.current_language()),
            )),
            FileSyncStatus::PartialFailure | FileSyncStatus::NeedsAttention => Some((
                "needs_attention",
                t(
                    i18n::I18nKey::FileSyncNeedsAttention,
                    self.app.current_language(),
                ),
            )),
            _ => None,
        };
        if let Some((category, text)) = notice {
            if !has_details && self.last_attach_error.as_deref() != Some(category) {
                show_notification(NotificationType::Warning, text, cx);
                self.last_attach_error = Some(category.to_owned());
            }
        } else {
            self.last_attach_error = None;
        }
        match summary {
            Ok(Some(summary)) if summary.state == attach => {
                let target = {
                    let config = self.app.config.lock().unwrap();
                    if config.webdav.enabled {
                        let path = if config.webdav.remote_path.is_empty() {
                            "Lumen"
                        } else {
                            &config.webdav.remote_path
                        };
                        format!(
                            "{} / {} [{}]",
                            config.webdav.endpoint, path, config.webdav.username
                        )
                    } else {
                        "Google Drive".to_owned()
                    }
                };
                let current: std::collections::HashSet<_> = summary.problems.into_iter().collect();
                let mut fresh: Vec<_> =
                    current.difference(&self.last_attachment_problems).collect();
                fresh.sort_by_key(|problem| &problem.attachment_id);
                let details: Vec<_> = fresh
                    .into_iter()
                    .map(|problem| {
                        crate::ui::dialogs::sync_status::format_attachment_file_problem(
                            problem,
                            &summary.run_id,
                            &target,
                            self.app.current_language(),
                        )
                    })
                    .collect();
                if !details.is_empty() {
                    show_notification(NotificationType::Warning, details.join("\n\n"), cx);
                }
                self.last_attachment_problems = current;
            }
            Ok(Some(_)) => {}
            Ok(None) => self.last_attachment_problems.clear(),
            Err(error) => log::error!("File sync diagnostic result unavailable: {error:#}"),
        }
    }

    pub fn new(
        app: Arc<MainApp>,
        data_store: gpui::Entity<DataStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // 同步初始主题
        let config = ConfigStore::global(cx).inner.clone();
        let (theme_mode, theme_style, ui_scale) = (
            config.ui.theme_mode.clone(),
            config.ui.theme_style.clone(),
            config.ui.ui_scale,
        );
        apply_theme(&theme_mode, &theme_style, ui_scale, cx);

        // UiState Global 已在 main.rs 中初始化，这里跳过
        let this_weak = cx.entity().downgrade();

        let literature_panel =
            cx.new(|_| LiteraturePanel::new(app.clone(), data_store.clone(), this_weak.clone()));

        let subscription_panel =
            cx.new(|_| SubscriptionPanel::new(app.clone(), data_store.clone(), this_weak.clone()));

        let literature_list =
            cx.new(|cx_inner| LiteratureListView::new(app.clone(), data_store.clone(), cx_inner));
        literature_list.update(cx, |this, cx| {
            this.register_actions(cx);
            this.set_parent_view(this_weak.clone());
        });

        // 绑定全局或局部快捷键
        let literature_detail =
            cx.new(|_| LiteratureDetailView::new(app.clone(), data_store.clone()));
        literature_detail.update(cx, |this, _| this.set_parent_view(this_weak.clone()));

        let subscription_list =
            cx.new(|cx_inner| SubscriptionListView::new(app.clone(), data_store.clone(), cx_inner));
        subscription_list.update(cx, |this, cx| {
            this.register_actions(cx);
            this.set_parent_view(this_weak.clone());
        });

        let subscription_detail =
            cx.new(|_cx| SubscriptionDetailView::new(app.clone(), data_store.clone()));

        let toolbar_view =
            cx.new(|cx| ToolbarView::new(app.clone(), data_store.clone(), window, cx));

        // 监听全局主题变化
        cx.observe_global::<gpui_component::Theme>(|_, cx| {
            cx.notify();
        })
        .detach();

        // 监听配置变更（主题/语言/缩放等）
        cx.observe_global::<ConfigStore>(|this, cx| {
            let view_mode = cx.global::<UiState>().view_mode;
            let language = cx.global::<ConfigStore>().current_language();
            cx.set_menus(build_app_menus(view_mode, language));
            this.pdf_tabs.set_language(language, cx);
            cx.notify();
        })
        .detach();

        // 订阅 DataStore 领域事件
        let data_store_entity = data_store.clone();
        cx.subscribe(
            &data_store_entity,
            |this, _entity: Entity<DataStore>, event: &DataStoreEvent, cx| match event {
                DataStoreEvent::DataChanged => {
                    this.literature_panel.update(cx, |_, cx| cx.notify());
                    this.subscription_panel.update(cx, |_, cx| cx.notify());
                    this.literature_list.update(cx, |panel, cx| {
                        panel.refresh_visible_literatures(cx);
                        cx.notify();
                    });
                    this.literature_detail.update(cx, |view, cx| {
                        view.reload_notes(cx);
                        cx.notify();
                    });
                    this.subscription_list.update(cx, |panel, cx| {
                        panel.refresh_visible_feed_items(cx);
                        cx.notify();
                    });
                    this.subscription_detail.update(cx, |_, cx| cx.notify());
                    // 通知所有处于激活/载入状态的 PDF 标签页重新加载笔记与会话
                    this.pdf_tabs.reload_all_pdf_tabs(cx);
                }
            },
        )
        .detach();

        // 广播通道（桥接 MainApp 非 GPUI 上下文 → 所有窗口）
        let (tx, _) = tokio::sync::broadcast::channel::<RefreshMsg>(32);
        let mut rx = tx.subscribe();
        *app.ctx.refresh_tx().lock().unwrap() = Some(tx);
        let data_store_for_spawn = data_store.clone();
        let this_weak: gpui::WeakEntity<Self> = cx.entity().downgrade();
        cx.spawn(move |_: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
            let mut cx = cx.clone();
            let this_weak = this_weak.clone();
            async move {
                loop {
                    match rx.recv().await {
                        Ok(RefreshMsg::DataChanged) => {
                            cx.update(|cx| {
                                data_store_for_spawn.update(cx, |store, cx| {
                                    if let Err(e) = store.refresh_from_db(cx) {
                                        log::error!("DataStore: bridge refresh_from_db 失败: {e}");
                                    }
                                });
                            });
                        }
                        Ok(RefreshMsg::UiChanged) => {
                            let _ = this_weak.update(&mut cx, |this, cx| {
                                this.literature_panel.update(cx, |_, cx| cx.notify());
                                cx.notify();
                                this.notify_attachment_sync_errors(cx);
                            });
                        }
                        Ok(RefreshMsg::AttachmentDownloadStarted) => {
                            let _ = this_weak.update(&mut cx, |this, cx| {
                                let lang = this.app.current_language();
                                show_notification(
                                    NotificationType::Info,
                                    t(I18nKey::AttachmentDownloading, lang).to_string(),
                                    cx,
                                );
                            });
                        }
                        Ok(RefreshMsg::AttachmentOpenNotice(notice)) => {
                            // 翻译只发生在 UI 层，使用接收事件时的当前语言；
                            // 每次打开动作最多一个 issue/error Toast，不经 UiChanged 重复弹出。
                            let (nt, key) = attachment_open_notice_kind(notice);
                            let _ = this_weak.update(&mut cx, |this, cx| {
                                let lang = this.app.current_language();
                                show_notification(nt, t(key, lang).to_string(), cx);
                            });
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                            log::warn!("RefreshMsg 通道滞后 {n} 条消息");
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        })
        .detach();

        // 注册全局快捷键
        cx.bind_keys([KeyBinding::new("escape", Cancel, None)]);

        let (saved_left, saved_right) = if let Ok(state) = app.local_state.read() {
            (state.left_sidebar_width, state.right_sidebar_width)
        } else {
            (None, None)
        };

        let mut main_window = Self {
            app: app.clone(),
            data_store,
            literature_panel,
            subscription_panel,
            literature_list,
            literature_detail,
            subscription_list,
            subscription_detail,
            toolbar_view: toolbar_view.clone(),
            left_width: saved_left.map_or(px(LEFT_SIDEBAR_DEFAULT_W), |v| {
                px((v as f32).clamp(LEFT_SIDEBAR_MIN_W, LEFT_SIDEBAR_MAX_W))
            }),
            right_width: saved_right.map_or(px(RIGHT_SIDEBAR_DEFAULT_W), |v| {
                px((v as f32).clamp(RIGHT_SIDEBAR_MIN_W, RIGHT_SIDEBAR_MAX_W))
            }),
            current_window_width: window.rem_size() * 75.0,
            current_window_height: window.rem_size() * 50.0,
            loading_modal: None,
            context_menu: None,
            active_popup_count: 0,
            pdf_tabs: crate::ui::views::PdfWindowController::new(app.clone()),
            tag_selector: None,
            pending_imports: Vec::new(),
            pending_selectors: Vec::new(),
            bounds_subscription: None,
            close_subscription: None,
            fetch_dialog: None,
            subscription_dialog: None,
            last_attach_error: None,
            last_attachment_problems: std::collections::HashSet::new(),
            toast_overlay: cx.new(|cx| ToastOverlay::new(window, cx)),
        };

        // 处理工具栏事件
        main_window.handle_toolbar_events(&toolbar_view, window, cx);

        // 启动恢复本机 PDF 标签页会话（仅懒加载上次激活的那一个）
        match main_window.app.local_state_manager.load_pdf_tab_session() {
            Ok(Some(session)) => {
                let literatures = main_window.data_store.read(cx).literatures.clone();
                main_window
                    .pdf_tabs
                    .restore_session(session, &literatures, cx);
            }
            Ok(None) => {}
            Err(err) => {
                log::warn!("MainWindow: 读取 PDF 标签页会话失败，已暂停恢复与保存: {err}");
                main_window.pdf_tabs.set_session_loaded(false);
            }
        }

        main_window
    }
}
