use crate::app_state::ui::UiState;
use crate::ui::actions::{
    AddSourceArxiv, AddSourceBibtex, AddSourceDblp, AddSourceDoi, AddSourceManual,
    AddSourceOpenalex, AddSubscription, DuplicateSearch, EmptyTrash,
};
use crate::ui::dialogs::FetchMode;
use crate::ui::views::settings::SettingsTab;
use components::{IconName, add_drag_behavior, make_window_controls};
use gpui::{
    DragMoveEvent, FontWeight, KeyDownEvent, MouseButton, SharedString, Window, div, px, rems,
};
#[cfg(not(windows))]
use gpui_component::InteractiveElementExt;
use gpui_component::{ActiveTheme, Icon, h_flex, v_flex};
use i18n::{I18nKey, t};
use services::query::data::AppViewMode;

use super::*;

const TOP_TAB_BAR_HEIGHT: f32 = 40.0;

impl MainWindow {
    fn render_top_tab_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let lang = self.app.current_language();
        let is_main_active = self.pdf_tabs.active_tab_id.is_none();

        let macos_traffic_safe = {
            let safe = div()
                .id("top-tab-macos-traffic-safe")
                .h_full()
                .w(rems(5.0))
                .flex_shrink_0();
            #[cfg(not(windows))]
            let safe = safe.on_double_click(|_, window, _| window.zoom_window());
            add_drag_behavior(safe, window, cx)
        };

        let home_tab = div()
            .id("top-tab-library")
            .h(px(30.0))
            .flex_shrink_0()
            .px(px(12.0))
            .rounded(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .cursor_pointer()
            .when(is_main_active, |this| this.bg(theme.background))
            .hover(|this| this.bg(theme.secondary))
            .active(|this| this.opacity(0.8))
            .on_click(cx.listener(|this, _, _, cx| {
                this.pdf_tabs.activate_library(cx);
            }))
            .child(
                Icon::new(IconName::Home)
                    .size(px(14.0))
                    .text_color(if is_main_active {
                        theme.primary
                    } else {
                        theme.muted_foreground
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_main_active {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .child(t(I18nKey::Library, lang)),
            );

        let pdf_tabs_strip = h_flex()
            .id("top-pdf-tabs-area")
            .h_full()
            .items_center()
            .gap_1()
            .overflow_x_scroll()
            .track_scroll(&self.pdf_tabs.tab_scroll_handle)
            .children(self.pdf_tabs.open_pdf_tab_order.iter().map(|doc_id| {
                let is_active = self.pdf_tabs.active_tab_id.as_deref() == Some(doc_id.as_str());
                let title = self
                    .pdf_tabs
                    .pdf_tab_info
                    .get(doc_id)
                    .map(|m| m.literature.title.as_str())
                    .unwrap_or(doc_id);
                let tab_id: SharedString = format!("top-tab-pdf-{doc_id}").into();
                let doc_id_for_click = doc_id.clone();
                let doc_id_for_close = doc_id.clone();

                div()
                    .id(tab_id)
                    .h(px(30.0))
                    .flex_shrink_0()
                    .min_w(px(120.0))
                    .max_w(px(200.0))
                    .pl(px(10.0))
                    .pr(px(6.0))
                    .rounded(px(6.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .cursor_pointer()
                    .when(is_active, |this| this.bg(theme.background))
                    .hover(|this| this.bg(theme.secondary))
                    .active(|this| this.opacity(0.8))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pdf_tabs.activate_pdf_tab(doc_id_for_click.clone(), cx);
                    }))
                    .child(
                        Icon::new(IconName::File)
                            .size(px(13.0))
                            .text_color(if is_active {
                                theme.primary
                            } else {
                                theme.muted_foreground
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_active {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            })
                            .child(title.to_string()),
                    )
                    .child(
                        div()
                            .id(format!("top-tab-close-{doc_id_for_close}"))
                            .w(px(18.0))
                            .h(px(18.0))
                            .flex_shrink_0()
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|this| this.bg(theme.border))
                            .active(|this| this.opacity(0.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.pdf_tabs.close_pdf_tab(&doc_id_for_close, cx);
                            }))
                            .child(
                                Icon::new(IconName::Close)
                                    .size(px(10.0))
                                    .text_color(theme.muted_foreground),
                            ),
                    )
                    .into_any_element()
            }));

        let drag_spacer = {
            let spacer = div().id("top-tab-drag-area").h_full().flex_grow(1.0);
            #[cfg(not(windows))]
            let spacer = spacer.on_double_click(|_, window, _| window.zoom_window());
            add_drag_behavior(spacer, window, cx)
        };

        let settings_btn = div()
            .id("top-tab-settings")
            .w(px(26.0))
            .h(px(26.0))
            .flex_shrink_0()
            .rounded(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|this| this.bg(theme.secondary))
            .active(|this| this.opacity(0.8))
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_settings_modal(cx, None);
            }))
            .child(
                Icon::new(IconName::Settings)
                    .size(px(14.0))
                    .text_color(theme.muted_foreground),
            );

        h_flex()
            .id("top-tab-bar")
            .w_full()
            .h(px(TOP_TAB_BAR_HEIGHT))
            .flex_shrink_0()
            .items_center()
            .bg(theme.sidebar)
            .border_b_1()
            .border_color(theme.border)
            .when(cfg!(target_os = "macos"), |this| {
                this.child(macos_traffic_safe)
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .overflow_hidden()
                    .child(home_tab)
                    .child(pdf_tabs_strip)
                    .child(drag_spacer),
            )
            .child(
                h_flex()
                    .h_full()
                    .flex_shrink_0()
                    .px_2()
                    .items_center()
                    .child(settings_btn),
            )
            .when(!cfg!(target_os = "macos"), |this| {
                this.child(make_window_controls(window, cx))
            })
    }

    fn render_sidebar_tab_bar(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ui = cx.global::<UiState>();
        let view_mode = ui.view_mode;
        let lang = self.app.current_language();

        h_flex()
            .px_5()
            .pt_3()
            .pb_3()
            .gap_4()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(
                div()
                    .id("tab-library")
                    .cursor_pointer()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(if view_mode == AppViewMode::Library {
                        cx.theme().sidebar_foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(t(I18nKey::Library, lang))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_view_mode(AppViewMode::Library, cx);
                    })),
            )
            .child(
                div()
                    .id("tab-subscription")
                    .cursor_pointer()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(if view_mode == AppViewMode::Subscription {
                        cx.theme().sidebar_foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(t(I18nKey::Subscription, lang))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_view_mode(AppViewMode::Subscription, cx);
                    })),
            )
    }

    fn render_main_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ui_state = cx.global::<UiState>();
        let view_mode = ui_state.view_mode;
        let has_selected_id = if view_mode == AppViewMode::Library {
            !ui_state.selected_literature_ids.is_empty()
        } else {
            !ui_state.selected_feed_item_ids.is_empty()
        };
        let left_width = self
            .left_width
            .clamp(px(LEFT_SIDEBAR_MIN_W), px(LEFT_SIDEBAR_MAX_W));
        let right_width = self
            .right_width
            .clamp(px(RIGHT_SIDEBAR_MIN_W), px(RIGHT_SIDEBAR_MAX_W));

        div()
            .flex()
            .flex_row()
            .flex_grow(1.0)
            .h_0()
            .relative()
            // 1. 左侧边栏
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h_full()
                    .w(left_width)
                    .bg(cx.theme().sidebar)
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .relative()
                    .child(self.render_sidebar_tab_bar(window, cx))
                    .child(if view_mode == AppViewMode::Library {
                        self.literature_panel.clone().into_any_element()
                    } else {
                        self.subscription_panel.clone().into_any_element()
                    }),
            )
            // 2. 主区域 — Column 2 (中间列表和其顶部的工具栏)
            .child(
                v_flex()
                    .flex_grow(1.0)
                    .min_w(px(CENTER_MIN_W))
                    .h_full()
                    .relative()
                    .child(
                        self.toolbar_view
                            .update(cx, |tb, cx| tb.render_bar(window, cx)),
                    )
                    .child(div().flex_grow(1.0).h_0().w_full().overflow_hidden().child(
                        if view_mode == AppViewMode::Library {
                            self.literature_list.clone().into_any_element()
                        } else {
                            self.subscription_list.clone().into_any_element()
                        },
                    ))
                    .children(
                        self.toolbar_view
                            .update(cx, |tb, cx| tb.render_dropdowns(cx)),
                    ),
            )
            // 3. 右侧详细面板 — Column 3 (仅在有选中项时显示)
            .when(has_selected_id, |this: gpui::Div| {
                let detail_content = if view_mode == AppViewMode::Library {
                    self.literature_detail.clone().into_any_element()
                } else {
                    self.subscription_detail.clone().into_any_element()
                };

                this.child(
                    div()
                        .h_full()
                        .w(right_width)
                        .border_l_1()
                        .border_color(cx.theme().border)
                        .child(detail_content),
                )
            })
            .when(has_selected_id, |this: gpui::Div| {
                this.child(layout::render_right_resizer(right_width, cx))
            })
            // 4. 左侧调节条
            .child(layout::render_left_resizer(left_width, cx))
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.current_window_width = window.bounds().size.width;
        self.current_window_height = window.bounds().size.height;

        let active_pdf = self.pdf_tabs.active_pdf_view();
        if let Some(ref view) = active_pdf {
            view.update(cx, |v, _| {
                v.set_tab_bar_offset_px(TOP_TAB_BAR_HEIGHT);
            });
        }

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "w"
                    && if cfg!(target_os = "macos") {
                        event.keystroke.modifiers.platform && !event.keystroke.modifiers.control
                    } else {
                        event.keystroke.modifiers.control && !event.keystroke.modifiers.platform
                    }
                    && !event.keystroke.modifiers.shift
                    && !event.keystroke.modifiers.alt
                    && let Some(id) = this.pdf_tabs.active_tab_id.clone()
                {
                    cx.stop_propagation();
                    this.pdf_tabs.close_pdf_tab(&id, cx);
                }
            }))
            .on_drag_move::<DraggedSidebar>(cx.listener(
                |this, event: &DragMoveEvent<DraggedSidebar>, _window, cx| {
                    use components::Side;
                    match event.drag(cx).0 {
                        Side::Left => {
                            this.left_width = event
                                .event
                                .position
                                .x
                                .clamp(px(LEFT_SIDEBAR_MIN_W), px(LEFT_SIDEBAR_MAX_W));
                        }
                        Side::Right => {
                            let window_width = this.current_window_width;
                            this.right_width = (window_width - event.event.position.x)
                                .clamp(px(RIGHT_SIDEBAR_MIN_W), px(RIGHT_SIDEBAR_MAX_W));
                        }
                    }
                    if let Ok(mut state) = this.app.local_state.write() {
                        state.left_sidebar_width = Some(f64::from(f32::from(this.left_width)));
                        state.right_sidebar_width = Some(f64::from(f32::from(this.right_width)));
                    }
                    cx.notify();
                },
            ))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                this.loading_modal = None;
                this.context_menu = None;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowAbout, _window, cx| {
                this.open_settings_modal(cx, Some(SettingsTab::About));
            }))
            .on_action(cx.listener(|this, _: &ShowSettings, _window, cx| {
                this.open_settings_modal(cx, None);
            }))
            // ── 文献库 / 订阅 上下文菜单 action ──
            .on_action(cx.listener(|this, _: &AddSourceManual, _window, cx| {
                this.open_manual_add_modal(cx);
            }))
            .on_action(cx.listener(|this, _: &AddSourceBibtex, window, cx| {
                this.open_fetch_modal(FetchMode::BibTeX, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddSourceDoi, window, cx| {
                this.open_fetch_modal(FetchMode::Doi, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddSourceArxiv, window, cx| {
                this.open_fetch_modal(FetchMode::ArXiv, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddSourceDblp, window, cx| {
                this.open_fetch_modal(FetchMode::Dblp, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddSourceOpenalex, window, cx| {
                this.open_fetch_modal(FetchMode::OpenAlex, window, cx);
            }))
            .on_action(cx.listener(|this, _: &DuplicateSearch, window, cx| {
                this.run_duplicate_detection(window, cx);
            }))
            // 添加订阅：以应用内 dialog 弹窗打开（替代原先的独立 OS 窗口）
            .on_action(cx.listener(|this, _: &AddSubscription, window, cx| {
                this.open_add_subscription_modal(window, cx);
            }))
            .on_action(cx.listener(|this, _: &EmptyTrash, _window, cx| {
                this.handle_empty_trash(cx);
            }))
            // 统一顶部标签栏 + 主内容区 / PDF 阅读器标签页宿主
            .child(self.render_top_tab_bar(window, cx))
            .child(if let Some(view) = active_pdf {
                div()
                    .flex_grow(1.0)
                    .h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(view)
                    .into_any_element()
            } else if let Some(active_id) = self.pdf_tabs.active_tab_id.clone() {
                let lang = self.app.current_language();
                let theme = cx.theme().clone();
                let load_error = self.pdf_tabs.tab_load_error(&active_id).map(str::to_owned);
                let retry_id = active_id.clone();
                let close_id = active_id;
                div()
                    .flex_grow(1.0)
                    .h_0()
                    .w_full()
                    .bg(theme.background)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(match load_error {
                        Some(msg) => v_flex()
                            .items_center()
                            .gap_3()
                            .child(div().text_sm().text_color(theme.danger).child(msg))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        gpui_component::button::Button::new("pdf-tab-retry")
                                            .label(t(I18nKey::Retry, lang))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.pdf_tabs.retry_tab_load(retry_id.clone(), cx);
                                            })),
                                    )
                                    .child(
                                        gpui_component::button::Button::new("pdf-tab-close")
                                            .label(t(I18nKey::Close, lang))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.pdf_tabs.close_pdf_tab(&close_id, cx);
                                            })),
                                    ),
                            )
                            .into_any_element(),
                        None => div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(t(I18nKey::AttachmentDownloading, lang))
                            .into_any_element(),
                    })
                    .into_any_element()
            } else {
                self.render_main_content(window, cx).into_any_element()
            })
            // 3. 菜单遮罩
            .children((self.context_menu.is_some()).then(|| {
                div()
                    .absolute()
                    .size_full()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.context_menu = None;
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.context_menu = None;
                            cx.notify();
                        }),
                    )
            }))
            // 4. 模态框浮层
            .child(self.toast_overlay.clone())
            .children(
                self.loading_modal
                    .as_ref()
                    .map(|message: &String| modals::render_loading_modal(message.clone(), cx)),
            )
            .children(modals::render_tag_selector(self, window, cx))
            .children(self.render_global_context_menu(cx))
            .children({
                if self.active_popup_count > 0 {
                    log::debug!(
                        "MODAL_DEBUG: render occluding overlay (popup_count={})",
                        self.active_popup_count
                    );
                    Some(div().absolute().size_full().occlude())
                } else {
                    None
                }
            })
    }
}
