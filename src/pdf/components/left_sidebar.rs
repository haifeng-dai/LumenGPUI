use crate::pdf::PdfReaderView;
use crate::pdf::types::{LeftSidebarTab, SearchMatch, SearchResultsDelegate, TOOLBAR_HEIGHT_REMS};
use components::IconName;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Div, Entity, InteractiveElement, MouseButton, MouseDownEvent,
    SharedString, Window, div, img, px, relative, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::list::{List, ListEvent};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Disableable, Icon, h_flex, label::Label, v_flex};
use i18n::I18nKey;
use log::debug;
use services::pdf::TextPageData;
use std::sync::Arc;

struct FlattenedOutlineItem {
    id: String,
    title: String,
    page_index: u16,
    depth: usize,
    has_children: bool,
}

fn thumbnail_refresh_decision(
    range_changed: bool,
    layout_refresh_pending: bool,
    resizing_left_sidebar: bool,
    eviction_pending: bool,
) -> (bool, bool) {
    if resizing_left_sidebar {
        return (true, false);
    }
    if !range_changed && !layout_refresh_pending && !eviction_pending {
        return (false, false);
    }
    (true, range_changed || layout_refresh_pending)
}

fn should_evict_thumbnail_cache(
    range_changed: bool,
    layout_refresh_pending: bool,
    eviction_pending: bool,
) -> bool {
    !range_changed && !layout_refresh_pending && eviction_pending
}

const LEFT_PAGER_HEIGHT_PX: f32 = 40.0;

impl PdfReaderView {
    pub(crate) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_left_sidebar_open {
            self.is_left_sidebar_open = true;
            self.apply_auto_fit(window, cx);
        }
        self.active_left_sidebar_tab = LeftSidebarTab::Search;
        if self.search_state.is_some() {
            self.ensure_search_text_storage();
            if let Some(ref state) = self.search_state
                && !state.query.is_empty()
            {
                self.re_run_search_from_storage(cx);
            }
        }
        if let Some(input) = self.search_input_state.clone() {
            window.on_next_frame(move |window, cx| {
                input.update(cx, |state, cx| state.focus(window, cx));
            });
        }
        cx.notify();
    }

    pub(crate) fn render_left_sidebar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();

        v_flex()
            .w(self.left_sidebar_width)
            .flex_shrink_0()
            .h_full()
            .bg(theme.sidebar)
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.close_thumbnail_context_menu(cx);
                this.annotation_context_menu = None;
                cx.notify();
            }))
            .child(
                // 侧边栏 Tab 切换（4 等宽）
                h_flex()
                    .w_full()
                    .h(rems(TOOLBAR_HEIGHT_REMS))
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Button::new("tab-thumbnails")
                                    .ghost()
                                    .icon(IconName::Pages)
                                    .h(rems(1.5))
                                    .w(rems(1.5))
                                    .text_color(
                                        if self.active_left_sidebar_tab
                                            == LeftSidebarTab::Thumbnails
                                        {
                                            theme.primary
                                        } else {
                                            theme.muted_foreground
                                        },
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_left_sidebar_tab = LeftSidebarTab::Thumbnails;
                                        this.search_text_storage = None;
                                        this.thumbnail_layout_refresh_pending = true;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Button::new("tab-outline")
                                    .ghost()
                                    .icon(IconName::Outline)
                                    .h(rems(1.5))
                                    .w(rems(1.5))
                                    .text_color(
                                        if self.active_left_sidebar_tab == LeftSidebarTab::Outline {
                                            theme.primary
                                        } else {
                                            theme.muted_foreground
                                        },
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_left_sidebar_tab = LeftSidebarTab::Outline;
                                        this.search_text_storage = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Button::new("tab-annotations")
                                    .ghost()
                                    .icon(IconName::Annotations)
                                    .h(rems(1.5))
                                    .w(rems(1.5))
                                    .text_color(
                                        if self.active_left_sidebar_tab
                                            == LeftSidebarTab::Annotations
                                        {
                                            theme.primary
                                        } else {
                                            theme.muted_foreground
                                        },
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_left_sidebar_tab = LeftSidebarTab::Annotations;
                                        this.search_text_storage = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Button::new("tab-search")
                                    .ghost()
                                    .icon(IconName::Search)
                                    .h(rems(1.5))
                                    .w(rems(1.5))
                                    .text_color(
                                        if self.active_left_sidebar_tab == LeftSidebarTab::Search {
                                            theme.primary
                                        } else {
                                            theme.muted_foreground
                                        },
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_search(window, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                // 侧边栏内容
                div().flex_1().min_h_0().w_full().overflow_hidden().child(
                    match self.active_left_sidebar_tab {
                        LeftSidebarTab::Thumbnails => {
                            self.render_thumbnail_list(window, cx).into_any_element()
                        }
                        LeftSidebarTab::Outline => self.render_outline_list(cx).into_any_element(),
                        LeftSidebarTab::Annotations => {
                            self.render_annotation_list(cx).into_any_element()
                        }
                        LeftSidebarTab::Search => {
                            self.render_search_content(window, cx).into_any_element()
                        }
                    },
                ),
            )
            .child(self.render_left_sidebar_pager(cx))
    }

    fn render_left_sidebar_pager(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let total = self.total_pages;
        let current_display = if total == 0 { 0 } else { self.current_page + 1 };
        h_flex()
            .w_full()
            .h(px(LEFT_PAGER_HEIGHT_PX))
            .flex_shrink_0()
            .px_2()
            .items_center()
            .justify_center()
            .gap_1()
            .border_t_1()
            .border_color(theme.border)
            .child(
                Button::new("pdf-prev")
                    .ghost()
                    .icon(IconName::ChevronLeft)
                    .h(rems(1.4))
                    .w(rems(1.4))
                    .disabled(total == 0 || self.current_page == 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.scroll_to_page(this.current_page.saturating_sub(1), px(0.0), cx);
                    })),
            )
            .child(
                div().px_2().child(
                    gpui_component::label::Label::new(format!("{current_display} / {total}"))
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM),
                ),
            )
            .child(
                Button::new("pdf-next")
                    .ghost()
                    .icon(IconName::ChevronRight)
                    .h(rems(1.4))
                    .w(rems(1.4))
                    .disabled(total == 0 || self.current_page as usize + 1 >= total)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.scroll_to_page(this.current_page.saturating_add(1), px(0.0), cx);
                    })),
            )
    }

    pub(crate) fn get_thumbnail_item_height(&self) -> f32 {
        let current_w = f32::from(self.left_sidebar_width);
        let padding = 40.0;
        let max_container_h = 240.0;
        let container_ratio = 1.35; // 接近 A4 比例

        // 计算当前侧边栏宽度对应的理想高度
        let ideal_h = (current_w - padding) * container_ratio;

        // 最终高度受限于最大高度
        let final_h = ideal_h.min(max_container_h);

        final_h + 20.0 // 加上页码间距 (减小至 20px)
    }

    pub(crate) fn render_thumbnail_list(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view_weak = cx.entity().downgrade();

        let list = div()
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.clear_thumbnail_selection(cx);
                }),
            )
            .child(
                gpui::list(self.thumbnail_list_state.clone(), move |index, _, cx| {
                    view_weak
                        .update(cx, |this, cx| {
                            this.render_thumbnail_item(index as u16, cx)
                                .into_any_element()
                        })
                        .unwrap_or_else(|_| div().into_any_element())
                })
                .size_full(),
            )
            .child(self.render_thumbnail_scrollbar(window, cx));

        list.size_full()
    }

    pub(crate) fn render_thumbnail_scrollbar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        if self.total_pages > 0 {
            let scroll_top = self.thumbnail_list_state.logical_scroll_top();
            let current_ix = scroll_top.item_ix;

            let item_height_px = self.get_thumbnail_item_height();
            let total_height_px = self.total_pages as f32 * item_height_px;

            let view_height_px = f32::from(window.viewport_size().height);
            let tab_bar_h_px = self.tab_bar_offset_px;
            let toolbar_h_px = f32::from(rems(TOOLBAR_HEIGHT_REMS).to_pixels(window.rem_size()));
            let sidebar_content_height_px =
                (view_height_px - tab_bar_h_px - 2.0 * toolbar_h_px - LEFT_PAGER_HEIGHT_PX)
                    .max(0.0);

            let scrollable_height_px = (total_height_px - sidebar_content_height_px).max(0.0);

            if scrollable_height_px <= 0.0 {
                return div();
            }

            let current_scroll_px =
                (current_ix as f32 * item_height_px) + f32::from(scroll_top.offset_in_item.abs());

            let scroll_ratio = (current_scroll_px / scrollable_height_px).clamp(0.0, 1.0);

            let thumb_height_pct = (sidebar_content_height_px
                / total_height_px.max(sidebar_content_height_px))
            .clamp(0.05, 1.0);
            let track_avail_pct = 1.0 - thumb_height_pct;
            let thumb_top_pct = scroll_ratio * track_avail_pct;

            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(12.0))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(
                        move |this: &mut Self,
                              event: &MouseDownEvent,
                              _window: &mut Window,
                              cx: &mut Context<Self>| {
                            let thumb_height_px = sidebar_content_height_px * thumb_height_pct;
                            this.thumbnail_drag_offset = thumb_height_px / 2.0;
                            this.is_dragging_thumbnail_scrollbar = true;
                            this.scroll_thumbnails_to_position(
                                event.position.y,
                                sidebar_content_height_px,
                                cx,
                            );
                        },
                    ),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(2.0))
                        .top(relative(thumb_top_pct))
                        .w(px(4.0))
                        .h(relative(thumb_height_pct))
                        .bg(theme.scrollbar_thumb.opacity(0.6))
                        .rounded_full()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(
                                move |this: &mut Self,
                                      event: &MouseDownEvent,
                                      _window: &mut Window,
                                      cx: &mut Context<Self>| {
                                    cx.stop_propagation();
                                    this.is_dragging_thumbnail_scrollbar = true;
                                    let tab_bar_h = this.tab_bar_offset_px;
                                    let toolbar_h = f32::from(
                                        gpui::rems(TOOLBAR_HEIGHT_REMS)
                                            .to_pixels(_window.rem_size()),
                                    );
                                    let mouse_y_rel =
                                        f32::from(event.position.y) - tab_bar_h - 2.0 * toolbar_h;
                                    let thumb_top_px = sidebar_content_height_px * thumb_top_pct;
                                    this.thumbnail_drag_offset = mouse_y_rel - thumb_top_px;
                                },
                            ),
                        ),
                )
        } else {
            div()
        }
    }

    /// 计算缩略图列表的可见范围（first, last），含上下各 1 页缓冲。
    pub(crate) fn calculate_visible_thumb_range(&self, window: &Window) -> (usize, usize) {
        if self.total_pages == 0 {
            return (0, 0);
        }

        let scroll_top = self.thumbnail_list_state.logical_scroll_top();
        let item_height = self.get_thumbnail_item_height();
        let tab_bar_h = self.tab_bar_offset_px;
        let toolbar_h = f32::from(rems(TOOLBAR_HEIGHT_REMS).to_pixels(window.rem_size()));
        let view_height = (f32::from(window.viewport_size().height)
            - tab_bar_h
            - 2.0 * toolbar_h
            - LEFT_PAGER_HEIGHT_PX)
            .max(0.0);

        // 视口顶部的绝对 Y
        let viewport_top_abs =
            scroll_top.item_ix as f32 * item_height + f32::from(scroll_top.offset_in_item);

        let first = (viewport_top_abs / item_height).floor() as usize;
        let last = ((viewport_top_abs + view_height) / item_height).ceil() as usize;

        (
            first.min(self.total_pages - 1),
            last.min(self.total_pages - 1),
        )
    }

    pub(crate) fn thumbnail_layout_metrics(&self, window: &Window) -> (f32, f32) {
        let toolbar_h = f32::from(rems(TOOLBAR_HEIGHT_REMS).to_pixels(window.rem_size()));
        (
            f32::from(self.left_sidebar_width),
            (f32::from(window.viewport_size().height)
                - self.tab_bar_offset_px
                - 2.0 * toolbar_h
                - LEFT_PAGER_HEIGHT_PX)
                .max(0.0),
        )
    }

    /// 淘汰可见范围 [keep_first-1, keep_last+1] 之外的缩略图数据。
    pub(crate) fn evict_distant_thumbnails(
        &mut self,
        keep_first: usize,
        keep_last: usize,
        _window: &mut Window,
    ) {
        let range_start = keep_first.saturating_sub(1);
        let range_end = (keep_last + 1).min(self.total_pages.saturating_sub(1));

        for i in 0..self.total_pages {
            if i >= range_start && i <= range_end {
                continue;
            }
            self.thumbnail_images[i] = None;
            self.thumbnail_text_data[i] = None;
        }
    }

    /// 对可见范围 [first-1, last+1] 内尚未渲染的缩略图发送渲染/文本请求。
    pub(crate) fn schedule_thumbnail_renders(
        &mut self,
        first: usize,
        last: usize,
        cx: &mut Context<Self>,
    ) {
        if self.render_suspended || self.worker_state != crate::pdf::types::WorkerState::Running {
            return;
        }

        let range_end = (last + 1).min(self.total_pages.saturating_sub(1));

        // 视区内的缩略图先发（上到下），缓冲页后发
        for page in first..=last.min(self.total_pages.saturating_sub(1)) {
            self.ensure_thumbnail_data_loaded(page, cx);
        }
        if first > 0 {
            self.ensure_thumbnail_data_loaded(first - 1, cx);
        }
        if range_end > last {
            self.ensure_thumbnail_data_loaded(range_end, cx);
        }
    }

    /// 对单个缩略图：若图像/文本缺失则发送对应请求。
    fn ensure_thumbnail_data_loaded(&mut self, page: usize, cx: &mut Context<Self>) {
        let page_u16 = page as u16;

        // 图像
        if self.thumbnail_images[page].is_none()
            && !self.thumb_render_requests_pending.contains(&page_u16)
        {
            self.thumb_render_requests_pending.insert(page_u16);
            self.log_pdf_render("thumb", page_u16, "request");
            self.pdf_service.send_thumbnail_render(page_u16);
        } else if self.thumbnail_images[page].is_none() {
            self.log_pdf_render("thumb", page_u16, "skip_pending");
        }

        // 文本
        self.ensure_thumbnail_text(page_u16, cx);
    }

    /// 同步缩略图可见范围并调度缺失数据。
    pub(crate) fn refresh_thumb_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.render_suspended {
            return;
        }
        let (first, last) = self.calculate_visible_thumb_range(window);
        let range_changed = first != self.visible_thumb_first || last != self.visible_thumb_last;
        let (layout_width, layout_height) = self.thumbnail_layout_metrics(window);
        let layout_changed = (layout_width - self.thumbnail_layout_width).abs() > 0.1
            || (layout_height - self.thumbnail_layout_height).abs() > 0.1;

        if layout_changed {
            self.thumbnail_layout_width = layout_width;
            self.thumbnail_layout_height = layout_height;
            self.thumbnail_layout_refresh_pending = true;
            self.thumbnail_eviction_pending = false;
        }

        let stable_eviction = should_evict_thumbnail_cache(
            range_changed,
            self.thumbnail_layout_refresh_pending,
            self.thumbnail_eviction_pending,
        );
        let layout_refresh = self.thumbnail_layout_refresh_pending;
        let (update_range, schedule) = thumbnail_refresh_decision(
            range_changed,
            self.thumbnail_layout_refresh_pending,
            self.is_resizing_left_sidebar,
            self.thumbnail_eviction_pending,
        );
        if !update_range {
            return;
        }

        if self.is_resizing_left_sidebar {
            self.visible_thumb_first = first;
            self.visible_thumb_last = last;
            self.thumbnail_layout_refresh_pending = true;
            return;
        }

        self.visible_thumb_first = first;
        self.visible_thumb_last = last;
        if schedule {
            let keep_start = first.saturating_sub(1);
            let keep_end = (last + 1).min(self.total_pages.saturating_sub(1));
            self.pdf_service
                .send_prune_thumbs(first, last, keep_start, keep_end);
            // Worker 立即裁剪队列，不能等滚动停止后淘汰图片时再清理请求。
            super::page::retain_page_requests(
                &mut self.thumb_render_requests_pending,
                keep_start..=keep_end,
            );
            self.schedule_thumbnail_renders(first, last, cx);
        }

        // 范围变化先补齐缺失页，连续滚动停止后的下一帧才执行淘汰。
        if stable_eviction {
            self.evict_distant_thumbnails(first, last, window);
            self.thumbnail_eviction_pending = false;
            self.thumbnail_response_keep_range = (
                first.saturating_sub(1),
                (last + 1).min(self.total_pages.saturating_sub(1)),
            );
        } else if range_changed && !layout_refresh {
            self.thumbnail_eviction_pending = true;
            self.thumbnail_response_keep_range.0 = self
                .thumbnail_response_keep_range
                .0
                .min(first.saturating_sub(1));
            self.thumbnail_response_keep_range.1 = self
                .thumbnail_response_keep_range
                .1
                .max((last + 1).min(self.total_pages.saturating_sub(1)));
        } else if layout_refresh {
            self.thumbnail_response_keep_range.0 = self
                .thumbnail_response_keep_range
                .0
                .min(first.saturating_sub(1));
            self.thumbnail_response_keep_range.1 = self
                .thumbnail_response_keep_range
                .1
                .max((last + 1).min(self.total_pages.saturating_sub(1)));
        }
        self.thumbnail_layout_refresh_pending = false;
    }

    /// 缩略图文字：使用固定 250px 宽度请求文字数据（generation=1）。
    /// 通过 `thumbnail_text_requests_pending` 防止重复请求，数据到达后存入 `thumbnail_text_data`。
    fn ensure_thumbnail_text(&mut self, page: u16, _cx: &mut Context<Self>) {
        const THUMB_TEXT_W: f32 = 250.0;
        if self
            .thumbnail_text_data
            .get(page as usize)
            .is_some_and(|d| d.is_some())
        {
            return;
        }
        if self.thumbnail_text_requests_pending.contains(&page) {
            return;
        }
        debug!(
            "left_sidebar: 请求第 {} 页缩略图文字 (W={})",
            page, THUMB_TEXT_W
        );
        self.thumbnail_text_requests_pending.insert(page);
        // 复用底层发送方法（计算 display_h + 调用 send_text）
        self.send_text_request(page, THUMB_TEXT_W, 1);
    }

    pub(crate) fn build_thumbnail_context_menu(
        &mut self,
        page_index: u16,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<PopupMenu> {
        let weak_self = cx.weak_entity();
        let lang = self.language;
        let app: &mut App = cx;

        let pages: Vec<u16> = self.selected_thumbnails.iter().copied().collect();
        let in_selection = pages.contains(&page_index);
        let multi = pages.len() > 1;
        let delete_page_label: SharedString = i18n::t(I18nKey::DeletePage, lang).into();
        let save_label: SharedString = i18n::t(I18nKey::Save, lang).into();

        PopupMenu::build(window, app, move |mut menu, _window, _cx| {
            let pages_for_menu = pages.clone();
            let n = pages_for_menu.len();
            // 每个 on_click 闭包需独立持有 weak_self / 页集合的副本（WeakEntity 不可 Copy）
            let weak_a = weak_self.clone();
            let weak_b = weak_self.clone();
            let weak_c = weak_self.clone();
            let weak_d = weak_self.clone();
            let pages_for_del = pages_for_menu.clone();
            let pages_for_save = pages_for_menu.clone();
            let pi_del = page_index;
            let pi_save = page_index;

            if in_selection && multi {
                // 批量删除选中页
                let batch_delete_label: SharedString =
                    format!("{} {} 页", delete_page_label, n).into();
                menu = menu.item(
                    PopupMenuItem::element(move |_window, cx| {
                        h_flex()
                            .gap_1()
                            .items_center()
                            .text_color(cx.theme().danger)
                            .child(Icon::new(IconName::Trash))
                            .child(div().child(batch_delete_label.clone()))
                    })
                    .on_click(move |_, _window, cx| {
                        if let Some(this) = weak_a.upgrade() {
                            this.update(cx, |this, cx| {
                                this.close_thumbnail_context_menu(cx);
                                this.delete_pages(&pages_for_del, cx);
                            });
                        }
                    }),
                );
                // 批量保存(导出)选中页
                let batch_save_label: SharedString = format!("{} {} 页", save_label, n).into();
                menu = menu.item(
                    PopupMenuItem::element(move |_window, _cx| {
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(Icon::new(IconName::File))
                            .child(div().child(batch_save_label.clone()))
                    })
                    .on_click(move |_, _window, cx| {
                        if let Some(this) = weak_b.upgrade() {
                            this.update(cx, |this, cx| {
                                this.close_thumbnail_context_menu(cx);
                                this.export_pages(&pages_for_save, cx);
                            });
                        }
                    }),
                );
            } else {
                // 单页删除
                menu = menu.item(
                    PopupMenuItem::element(move |_window, cx| {
                        h_flex()
                            .gap_1()
                            .items_center()
                            .text_color(cx.theme().danger)
                            .child(Icon::new(IconName::Trash))
                            .child(div().child(delete_page_label.clone()))
                    })
                    .on_click(move |_, _window, cx| {
                        if let Some(this) = weak_c.upgrade() {
                            this.update(cx, |this, cx| {
                                this.close_thumbnail_context_menu(cx);
                                this.delete_pages(&[pi_del], cx);
                            });
                        }
                    }),
                );
                // 单页保存(导出)
                menu = menu.item(
                    PopupMenuItem::element(move |_window, _cx| {
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(Icon::new(IconName::File))
                            .child(div().child(save_label.clone()))
                    })
                    .on_click(move |_, _window, cx| {
                        if let Some(this) = weak_d.upgrade() {
                            this.update(cx, |this, cx| {
                                this.close_thumbnail_context_menu(cx);
                                this.export_pages(&[pi_save], cx);
                            });
                        }
                    }),
                );
            }
            menu
        })
    }

    pub(crate) fn render_thumbnail_item(
        &mut self,
        page_index: u16,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();

        let is_current = self.current_page == page_index;
        let is_selected = self.selected_thumbnails.contains(&page_index);

        // 统一尺寸逻辑
        let current_sidebar_w = f32::from(self.left_sidebar_width);
        let max_container_h = 240.0;
        let container_ratio = 1.35;
        let padding = 40.0;

        // 计算容器尺寸
        let container_h = ((current_sidebar_w - padding) * container_ratio).min(max_container_h);
        let container_w = container_h / container_ratio;

        let item_height = self.get_thumbnail_item_height();

        // 获取页面真实比例
        let (pdf_w, pdf_h) = self
            .page_sizes
            .get(page_index as usize)
            .copied()
            .unwrap_or((612.0, 792.0));
        let aspect_ratio = pdf_h / pdf_w;

        // 在固定比例容器内缩放图片 (Fit-in)
        let thumb_w;
        let thumb_h;
        if aspect_ratio > container_ratio {
            thumb_h = container_h;
            thumb_w = thumb_h / aspect_ratio;
        } else {
            thumb_w = container_w;
            thumb_h = thumb_w * aspect_ratio;
        }

        v_flex()
            .id(("thumbnail-item", page_index as usize))
            .w_full()
            .h(px(item_height))
            .items_center()
            .justify_center()
            .child(
                // 固定比例的卡片容器
                div()
                    .relative()
                    .w(px(container_w))
                    .h(px(container_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        // 实际的缩略图内容
                        div()
                            .relative()
                            .w(px(thumb_w))
                            .h(px(thumb_h))
                            .bg(self.page_color_mode.bg_color())
                            .shadow_sm()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                                    cx.stop_propagation();
                                    let cmd = event.modifiers.platform;
                                    let shift = event.modifiers.shift;
                                    if cmd {
                                        this.toggle_thumbnail_selection(page_index, cx);
                                    } else if shift {
                                        this.range_select_thumbnails(page_index, cx);
                                    } else {
                                        this.clear_thumbnail_selection(cx);
                                        this.scroll_to_page(page_index, px(0.0), cx);
                                    }
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    if !this.selected_thumbnails.contains(&page_index) {
                                        this.select_thumbnail(page_index, cx);
                                    }
                                    let menu =
                                        this.build_thumbnail_context_menu(page_index, window, cx);
                                    let local_pos = gpui::point(
                                        event.position.x,
                                        px((f32::from(event.position.y) - this.tab_bar_offset_px)
                                            .max(0.0)),
                                    );
                                    this.thumbnail_context_menu = Some((local_pos, menu));
                                    cx.notify();
                                }),
                            )
                            // 缩略图注释 overlay（Rectangle 即时显示，Highlight/Underline 等待文字数据到达）
                            .when_some(
                                self.render_thumbnail_annotation_overlay(
                                    page_index, thumb_w, thumb_h,
                                ),
                                |this, overlay| this.child(overlay),
                            )
                            .child(
                                div().size_full().overflow_hidden().child(
                                    match self
                                        .thumbnail_images
                                        .get(page_index as usize)
                                        .and_then(|img| img.as_ref())
                                    {
                                        Some(img_src) => {
                                            img(img_src.clone()).size_full().into_any_element()
                                        }
                                        None => {
                                            // 缩略图在文档加载时已一次性请求，这里只显示空白
                                            div().size_full().into_any_element()
                                        }
                                    },
                                ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .when(is_current || is_selected, |s: Div| {
                                        s.border_3().border_color(theme.primary)
                                    })
                                    .when(!is_current && !is_selected, |s: Div| {
                                        s.border_1().border_color(theme.border.opacity(0.3))
                                    })
                                    .rounded(px(2.0)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .bottom_1()
                                    .right_1()
                                    .px_1()
                                    .rounded(px(2.0))
                                    .bg(if is_current {
                                        theme.primary
                                    } else {
                                        theme.background.opacity(0.8)
                                    })
                                    .child(
                                        Label::new(format!("{}", page_index + 1))
                                            .text_xs()
                                            .when(is_current, |l: Label| {
                                                l.text_color(theme.primary_foreground)
                                                    .font_weight(gpui::FontWeight::BOLD)
                                            })
                                            .when(!is_current, |l: Label| {
                                                l.text_color(theme.foreground)
                                            }),
                                    ),
                            ),
                    ),
            )
    }

    /// 渲染缩略图上的注释 overlay。Rectangle 即时显示，Highlight/Underline 需等 text_data 到达（滞后更新）。
    pub(crate) fn render_thumbnail_annotation_overlay(
        &mut self,
        page_index: u16,
        thumb_w: f32,
        thumb_h: f32,
    ) -> Option<AnyElement> {
        let anns = self.collect_annotations_for_page(page_index);
        if anns.is_empty() {
            return None;
        }

        let thumb_text = self
            .thumbnail_text_data
            .get(page_index as usize)
            .and_then(|d| d.as_ref());
        let mut elements: Vec<AnyElement> = Vec::new();

        for ann in &anns {
            let color = Self::get_annotation_gpui_color(ann.color, &ann.kind);
            match &ann.kind {
                services::pdf::AnnotationKind::Highlight
                | services::pdf::AnnotationKind::Underline => {
                    if let Some(ref range) = ann.range
                        && let Some(td) = thumb_text
                        && page_index >= range.start_page
                        && page_index <= range.end_page_or()
                    {
                        let start = if page_index == range.start_page {
                            range.start_char
                        } else {
                            0
                        };
                        let end = if page_index == range.end_page_or() {
                            range.end_char
                        } else {
                            td.chars.len().saturating_sub(1)
                        };
                        if start <= end && end < td.chars.len() {
                            let blocks = td.merge_char_blocks(start, end);
                            let scale = thumb_w / td.display_w;
                            for &(bx, by, b_max_x, b_max_y) in &blocks {
                                elements.push(Self::create_annotation_element(
                                    bx * scale,
                                    by * scale,
                                    b_max_x * scale,
                                    b_max_y * scale,
                                    color,
                                    &ann.kind,
                                ));
                            }
                        }
                    }
                }
                services::pdf::AnnotationKind::Rectangle { x, y, w, h } => {
                    let rx_px = x * thumb_w;
                    let ry_px = y * thumb_h;
                    let rw_px = w * thumb_w;
                    let rh_px = h * thumb_h;
                    let mut rect = div()
                        .absolute()
                        .left(px(rx_px))
                        .top(px(ry_px))
                        .w(px(rw_px.max(1.0)))
                        .h(px(rh_px.max(1.0)))
                        .rounded(px(2.0))
                        .border_color(color);
                    rect = rect.border_1();
                    elements.push(rect.into_any_element());
                }
            }
        }

        if elements.is_empty() {
            return None;
        }

        Some(
            div()
                .absolute()
                .inset_0()
                .children(elements)
                .into_any_element(),
        )
    }

    pub(crate) fn render_outline_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        if self.outlines.is_none() {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    Label::new(i18n::t(I18nKey::LoadingOutline, self.language))
                        .text_color(theme.muted_foreground),
                )
                .into_any_element();
        }

        let mut flattened = Vec::new();
        if let Some(outlines) = &self.outlines {
            self.flatten_outlines(outlines, &mut flattened);
        }

        if flattened.is_empty() {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    Label::new(i18n::t(I18nKey::NoOutline, self.language))
                        .text_color(theme.muted_foreground),
                )
                .into_any_element();
        }

        let list_items = flattened
            .into_iter()
            .map(|item| {
                let is_expanded = self.expanded_outlines.contains(&item.id);
                let page = item.page_index;
                let id = item.id.clone();

                let arrow_id = id.clone();
                let text_id = id.clone();
                let container_id = id.clone();

                v_flex()
                    .w_full()
                    .id(gpui::SharedString::from(format!(
                        "outline-{}",
                        container_id
                    )))
                    .child(
                        h_flex()
                            .w_full()
                            .p_1()
                            .hover(|s| s.bg(theme.muted.opacity(0.5)))
                            .cursor_pointer()
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!(
                                        "outline-arrow-{}",
                                        arrow_id
                                    )))
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(item.has_children, |this| {
                                        let arrow_id = arrow_id.clone();
                                        this.on_click(cx.listener(move |this, _, _, cx| {
                                            if this.expanded_outlines.contains(&arrow_id) {
                                                this.expanded_outlines.remove(&arrow_id);
                                            } else {
                                                this.expanded_outlines.insert(arrow_id.clone());
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            Icon::new(if is_expanded {
                                                IconName::ChevronDown
                                            } else {
                                                IconName::ChevronRight
                                            })
                                            .size(px(10.0)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!(
                                        "outline-text-{}",
                                        text_id
                                    )))
                                    .flex_grow(1.0)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.scroll_to_page(page, px(0.0), cx);
                                    }))
                                    .child(
                                        Label::new(item.title)
                                            .text_sm()
                                            .text_color(theme.foreground),
                                    ),
                            )
                            .pl(px(item.depth as f32 * 12.0)),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        div()
            .size_full()
            .overflow_y_scrollbar()
            .child(v_flex().w_full().p_2().children(list_items))
            .into_any_element()
    }

    fn flatten_outlines(
        &self,
        items: &[services::pdf::navigation::OutlineEntry],
        result: &mut Vec<FlattenedOutlineItem>,
    ) {
        let mut hidden_below_level: Option<usize> = None;
        for (i, item) in items.iter().enumerate() {
            if let Some(hidden_lvl) = hidden_below_level {
                if item.level > hidden_lvl {
                    continue;
                }
                hidden_below_level = None;
            }
            let id = format!("{i}-{}", item.title);
            let has_children = items.get(i + 1).is_some_and(|next| next.level > item.level);
            let is_expanded = self.expanded_outlines.contains(&id);
            let page_index = match item.target {
                Some(services::pdf::navigation::LinkTarget::Page { page, .. }) => page as u16,
                _ => 0,
            };
            result.push(FlattenedOutlineItem {
                id: id.clone(),
                title: item.title.clone(),
                page_index,
                depth: item.level,
                has_children,
            });
            if has_children && !is_expanded {
                hidden_below_level = Some(item.level);
            }
        }
    }

    pub(crate) fn render_annotation_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut annotations: Vec<_> = self
            .annotation_state
            .annotations
            .values()
            .flatten()
            .filter(|a| !a.is_deleted)
            .cloned()
            .collect();

        // 按页码和时间排序
        annotations.sort_by(|a, b| a.page.cmp(&b.page).then(a.created_at.cmp(&b.created_at)));

        let editing_id = self.editing_note_sidebar_id.clone();
        let editing_input = self.editing_note_sidebar_input.clone();

        let list_items = annotations
            .into_iter()
            .map(|ann| {
                let kind_text = match ann.kind {
                    services::pdf::AnnotationKind::Highlight => {
                        i18n::t(I18nKey::Highlight, self.language)
                    }
                    services::pdf::AnnotationKind::Underline => {
                        i18n::t(I18nKey::Underline, self.language)
                    }
                    services::pdf::AnnotationKind::Rectangle { .. } => {
                        i18n::t(I18nKey::RectangleAnnotation, self.language)
                    }
                };

                let color_hsla = ann.color.to_hsla();

                let page = ann.page;
                let ann_page_range = ann.range.as_ref().map(|r| r.end_page_or());
                let ann_id_left = ann.id.clone();
                let ann_id = ann.id.clone();
                let ann_id_edit = ann.id.clone();
                let start_char = ann.range.as_ref().map(|r| r.start_char);
                let end_char = ann.range.as_ref().map(|r| r.end_char);
                let range_start_page = ann.range.as_ref().map(|r| r.start_page);
                let range_end_page = ann.range.as_ref().map(|r| r.end_page_or());
                let is_editing = editing_id.as_ref() == Some(&ann.id);
                let note_text = ann.note.clone().unwrap_or_default();

                v_flex()
                    .id(gpui::SharedString::from(ann.id.clone()))
                    .w_full()
                    .p_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .hover(|s| s.bg(theme.muted.opacity(0.5)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let toolbar_height =
                            f32::from(rems(TOOLBAR_HEIGHT_REMS).to_pixels(window.rem_size()));
                        let tab_bar_h = this.tab_bar_offset_px;
                        let content_height =
                            f32::from(window.viewport_size().height) - tab_bar_h - toolbar_height;
                        let ann_id = ann_id_left.clone();
                        match (start_char, end_char, range_start_page, range_end_page) {
                            (Some(s), Some(e), Some(sp), Some(ep)) => {
                                // 文本已就绪 → 立即计算并跳转
                                if this
                                    .page_text_data
                                    .get(sp as usize)
                                    .and_then(|d| d.as_ref())
                                    .is_some()
                                    && this
                                        .page_text_data
                                        .get(ep as usize)
                                        .and_then(|d| d.as_ref())
                                        .is_some()
                                {
                                    let (target_page, offset) =
                                        this.annotation_scroll_offset(sp, s, ep, e, content_height);
                                    this.annotation_state.selected_id = Some(ann_id);
                                    this.scroll_to_page(target_page, offset, cx);
                                } else {
                                    // 文本数据在文档加载时已一次性请求，这里直接跳转
                                    this.annotation_state.selected_id = Some(ann_id.clone());
                                    let (target_page, offset) =
                                        this.annotation_scroll_offset(sp, s, ep, e, content_height);
                                    this.scroll_to_page(target_page, offset, cx);
                                }
                            }
                            _ => {
                                this.annotation_state.selected_id = Some(ann_id);
                                this.scroll_to_page(page, px(0.0), cx);
                            }
                        }
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            let id = ann_id.clone();
                            this.annotation_state.selected_id = Some(id.clone());
                            let menu = this.build_annotation_context_menu(&id, true, window, cx);
                            let local_pos = gpui::point(
                                event.position.x,
                                px((f32::from(event.position.y) - this.tab_bar_offset_px).max(0.0)),
                            );
                            this.annotation_context_menu = Some((local_pos, menu));
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div().w(px(12.0)).h(px(12.0)).rounded_full().bg(color_hsla),
                                    )
                                    .child(
                                        Label::new(kind_text)
                                            .text_sm()
                                            .text_color(theme.foreground),
                                    ),
                            )
                            .child(
                                Label::new(if ann_page_range.is_some_and(|ep| ep != page) {
                                    i18n::tf(
                                        I18nKey::PageRange,
                                        self.language,
                                        &[
                                            &(page + 1).to_string(),
                                            &(ann_page_range.unwrap() + 1).to_string(),
                                        ],
                                    )
                                } else {
                                    i18n::tf(
                                        I18nKey::SinglePage,
                                        self.language,
                                        &[&(page + 1).to_string()],
                                    )
                                })
                                .text_xs()
                                .text_color(theme.muted_foreground),
                            ),
                    )
                    .when(is_editing, |this| {
                        if let Some(input) = &editing_input {
                            this.child(
                                v_flex()
                                    .w_full()
                                    .mt_1()
                                    .id(gpui::SharedString::from(format!(
                                        "sidebar-note-edit-{ann_id_edit}"
                                    )))
                                    // 阻止事件冒泡到列表项/父容器，避免点击输入框时被关闭
                                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(|_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .child(gpui_component::input::Textarea::new(input).w_full())
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .justify_end()
                                            .gap_2()
                                            .mt_1()
                                            .child(
                                                div()
                                                    .cursor_pointer()
                                                    .rounded_sm()
                                                    .hover(|s| {
                                                        s.bg(gpui::transparent_black().opacity(0.1))
                                                    })
                                                    .child(
                                                        Icon::new(IconName::Check).size(px(16.0)),
                                                    )
                                                    .on_mouse_up(
                                                        gpui::MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            this.save_sidebar_note(cx);
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .cursor_pointer()
                                                    .rounded_sm()
                                                    .hover(|s| {
                                                        s.bg(gpui::transparent_black().opacity(0.1))
                                                    })
                                                    .child(
                                                        Icon::new(IconName::Close).size(px(16.0)),
                                                    )
                                                    .on_mouse_up(
                                                        gpui::MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            this.cancel_sidebar_note(cx);
                                                        }),
                                                    ),
                                            ),
                                    ),
                            )
                        } else {
                            this
                        }
                    })
                    .when(!is_editing && !note_text.is_empty(), |this| {
                        this.child(
                            div()
                                .w_full()
                                .mt_1()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(note_text),
                        )
                    })
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        v_flex().size_full().child(
            div()
                .size_full()
                .id("annotation-list-root")
                // 在侧栏内编辑备注时不因 mouse_down 冒泡误关输入框
                .on_click(cx.listener(|this, _, _, cx| {
                    this.annotation_state.toolbar = None;
                    this.annotation_toolbar_menu = None;
                    this.annotation_context_menu = None;
                    // 侧栏备注编辑中不清空 editing_note_sidebar_*
                    if this.editing_note_sidebar_id.is_none() {
                        this.annotation_state.note_editor = None;
                        this.note_input_state = None;
                        this.note_input_sub = None;
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .size_full()
                        .overflow_y_scrollbar()
                        .children(list_items),
                ),
        )
    }

    // ── 搜索方法 ──────────────────────────────────────────

    pub(crate) fn search_context_text(&mut self, m: &SearchMatch) -> String {
        let data = self
            .page_text_data
            .get(m.page_index as usize)
            .and_then(|d| d.as_ref())
            .map(|a| a.as_ref())
            .or_else(|| {
                self.search_text_storage
                    .as_ref()
                    .and_then(|s| s.get(m.page_index as usize))
                    .and_then(|opt| opt.as_ref())
                    .map(Arc::as_ref)
            });

        Self::format_context_text(data, m)
    }

    fn format_context_text(data: Option<&TextPageData>, m: &SearchMatch) -> String {
        if let Some(data) = data {
            let ctx_start = m.start_char.saturating_sub(20);
            let ctx_end = (m.end_char + 20).min(data.chars.len());
            let mut snippet: String = data
                .chars
                .get(ctx_start..ctx_end)
                .map(|slice| slice.iter().map(|c| c.char).collect())
                .unwrap_or_default();
            snippet = snippet.replace('\r', " ");
            snippet = snippet.replace('\n', " ");
            if snippet.chars().count() > 50 {
                format!("{}...", snippet.chars().take(50).collect::<String>())
            } else {
                snippet
            }
        } else {
            String::new()
        }
    }

    pub(crate) fn render_search_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.search_input_state.is_none() {
            let entity = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(i18n::t(I18nKey::SearchInputPlaceholder, self.language))
            });
            if let Some(ref state) = self.search_state {
                entity.update(cx, |s, cx| {
                    s.set_value(&state.query, window, cx);
                });
            }

            let sub = cx.subscribe(
                &entity,
                |this: &mut PdfReaderView,
                 _emitter: gpui::Entity<InputState>,
                 event: &InputEvent,
                 cx: &mut Context<PdfReaderView>| {
                    if let InputEvent::Change = event
                        && let Some(input) = &this.search_input_state
                    {
                        let text = input.read(cx).text().to_string();
                        this.perform_search(&text, cx);
                    }
                },
            );
            entity.update(cx, |state, inner_cx| {
                state.focus(window, inner_cx);
            });
            self.search_input_sub = Some(sub);
            self.search_input_state = Some(entity);
        }

        if self.search_list_state.is_none() {
            let delegate = SearchResultsDelegate {
                items: Vec::new(),
                active_match_idx: None,
                selected_idx: None,
            };
            let list_state =
                cx.new(|cx| gpui_component::list::ListState::new(delegate, window, cx));
            let sub = cx.subscribe(
                &list_state,
                |this: &mut PdfReaderView,
                 _: gpui::Entity<gpui_component::list::ListState<SearchResultsDelegate>>,
                 event: &ListEvent,
                 cx: &mut Context<PdfReaderView>| {
                    match event {
                        ListEvent::Confirm(ix) | ListEvent::Select(ix) => {
                            if let Some(ref mut state) = this.search_state {
                                state.active_match_idx = Some(ix.row);
                                if let Some(m) = state.active_match().cloned() {
                                    let (target_page, offset) = this.annotation_scroll_offset(
                                        m.page_index,
                                        m.start_char,
                                        m.page_index,
                                        m.end_char,
                                        this.search_content_height,
                                    );
                                    this.scroll_to_page(target_page, offset, cx);
                                }
                            }
                        }
                        _ => {}
                    }
                },
            );
            self.search_list_sub = Some(sub);
            self.search_list_state = Some(list_state);
        }

        let theme = cx.theme();
        let muted = theme.muted_foreground;

        let results_info = match &self.search_state {
            Some(state) if !state.query.is_empty() => {
                let total = state.total_matches();
                let current = state.active_match_idx.map(|i| i + 1).unwrap_or(0);
                Some(format!("{}/{}", current, total))
            }
            _ => None,
        };

        v_flex()
            .size_full()
            .child(
                v_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_1()
                            .child(if let Some(input) = &self.search_input_state {
                                Input::new(input).w_full().into_any_element()
                            } else {
                                div().into_any_element()
                            })
                            .when_some(self.search_state.as_ref(), |this, state| {
                                if !state.query.is_empty() {
                                    this.child(
                                        Button::new("search-clear")
                                            .ghost()
                                            .icon(IconName::Close)
                                            .h(rems(1.5))
                                            .w(rems(1.5))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if let Some(input) = &this.search_input_state {
                                                    input.update(cx, |s, icx| {
                                                        s.set_value("", window, icx);
                                                    });
                                                }
                                                this.search_state = None;
                                                this.search_text_storage = None;
                                                if let Some(ls) = &this.search_list_state {
                                                    ls.update(cx, |s, _| {
                                                        s.delegate_mut().items.clear();
                                                    });
                                                }
                                                cx.notify();
                                            })),
                                    )
                                } else {
                                    this
                                }
                            }),
                    )
                    .when_some(results_info, |this, info| {
                        this.child(
                            h_flex()
                                .w_full()
                                .justify_center()
                                .child(Label::new(info).text_sm().text_color(muted)),
                        )
                    }),
            )
            .child(
                v_flex()
                    .flex_grow(1.0)
                    .h_0()
                    .w_full()
                    .px_3()
                    .pb_3()
                    .overflow_y_scrollbar()
                    .child({
                        if let Some(ref state) = self.search_state {
                            if !state.results.is_empty() {
                                if let Some(ref list_state) = self.search_list_state {
                                    List::new(list_state).flex_1().w_full().into_any_element()
                                } else {
                                    div().into_any_element()
                                }
                            } else if !state.query.is_empty() {
                                div().into_any_element()
                            } else {
                                v_flex()
                                    .size_full()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Label::new(i18n::t(I18nKey::SearchInPdf, self.language))
                                            .text_color(muted),
                                    )
                                    .into_any_element()
                            }
                        } else {
                            v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .child(
                                    Label::new(i18n::t(I18nKey::SearchInPdf, self.language))
                                        .text_color(muted),
                                )
                                .into_any_element()
                        }
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod thumbnail_refresh_tests {
    use super::{should_evict_thumbnail_cache, thumbnail_refresh_decision};

    #[test]
    fn layout_change_updates_range_without_eviction() {
        assert_eq!(
            thumbnail_refresh_decision(true, true, false, false),
            (true, true)
        );
    }

    #[test]
    fn scrolling_updates_without_immediate_eviction() {
        assert_eq!(
            thumbnail_refresh_decision(true, false, false, false),
            (true, true)
        );
        assert!(!should_evict_thumbnail_cache(true, false, true));
    }

    #[test]
    fn unchanged_range_does_nothing() {
        assert_eq!(
            thumbnail_refresh_decision(false, false, false, false),
            (false, false)
        );
    }

    #[test]
    fn resizing_only_records_range() {
        assert_eq!(
            thumbnail_refresh_decision(true, false, true, false),
            (true, false)
        );
    }

    #[test]
    fn stable_frame_is_the_only_eviction_point() {
        assert!(!should_evict_thumbnail_cache(true, false, true));
        assert!(!should_evict_thumbnail_cache(false, true, true));
        assert!(should_evict_thumbnail_cache(false, false, true));
    }
}
