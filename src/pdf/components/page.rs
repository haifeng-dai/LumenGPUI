use super::super::PdfReaderView;
use crate::pdf::helpers;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, InteractiveElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, ScrollEvent, Styled, Window, div, img, px,
};
use gpui_component::{ActiveTheme, v_flex};
use log::debug;
use services::pdf::TextPageData;
use std::sync::Arc;

pub(super) fn retain_page_requests(
    pending: &mut std::collections::HashSet<u16>,
    keep: std::ops::RangeInclusive<usize>,
) {
    pending.retain(|&page| keep.contains(&usize::from(page)));
}

fn thumbnail_response_in_keep_range(
    page: usize,
    keep_range: (usize, usize),
    total_pages: usize,
) -> bool {
    total_pages == 0 || (page >= keep_range.0 && page <= keep_range.1)
}

impl PdfReaderView {
    // 诊断日志统一使用界面页码，未初始化的可见范围显示为 None。
    pub(crate) fn log_pdf_render(&self, kind: &str, page: u16, event: &str) {
        if !log::log_enabled!(log::Level::Debug) {
            return;
        }
        let (first, last, pending) = if kind == "thumb" {
            (
                self.visible_thumb_first,
                self.visible_thumb_last,
                &self.thumb_render_requests_pending,
            )
        } else {
            (
                self.visible_page_first,
                self.visible_page_last,
                &self.page_render_requests_pending,
            )
        };
        debug!(
            "PDFRender doc={} kind={kind} page={} event={event} gen={} visible={:?} pending={} suspended={}",
            self.pdf_service.get_doc_id(),
            usize::from(page) + 1,
            self.pdf_service.current_render_generation(),
            first
                .checked_add(1)
                .map(|start| start..=last.saturating_add(1)),
            pending.contains(&page),
            self.render_suspended
        );
    }

    /// 统一后台 SVG 解析/光栅化入口。`parsed` 为 `Some` 时免重解析；
    /// `request` 含代次、类型和页号，在解析失败、光栅化前及完成回调均校验暂停与代次，
    /// 浮图（PinSvg）传入 `None` 以豁免。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_svg_raster(
        &mut self,
        svg: Option<Arc<String>>,
        parsed: Option<Arc<gpui::ParsedSvg>>,
        target_px: i32,
        request: Option<(u64, &'static str, u16)>,
        cx: &mut Context<Self>,
        still_needed: impl FnOnce(&Self) -> bool + 'static,
        on_done: impl FnOnce(
            &mut Self,
            Result<(Arc<gpui::ParsedSvg>, Arc<gpui::RenderImage>), String>,
            &mut Context<Self>,
        ) + 'static,
    ) {
        let renderer = cx.svg_renderer();
        let target_size = gpui::size(gpui::DevicePixels(target_px), gpui::DevicePixels(target_px));
        let is_gen_valid = move |this: &Self| match request {
            Some((expected, kind, page)) => {
                let valid = !this.render_suspended
                    && this.pdf_service.current_render_generation() == expected;
                if !valid {
                    this.log_pdf_render(kind, page, "drop_stale_raster");
                }
                valid
            }
            None => true,
        };
        cx.spawn(async move |this, cx| {
            let parsed_res = match parsed {
                Some(p) => Ok(p),
                None => {
                    let parser = renderer.clone();
                    cx.background_executor()
                        .spawn(async move {
                            let raw = svg.ok_or_else(|| "missing SVG source".to_string())?;
                            Ok::<_, String>(Arc::new(
                                parser
                                    .parse_svg(raw.as_bytes())
                                    .map_err(|e| e.to_string())?,
                            ))
                        })
                        .await
                }
            };
            let parsed = match parsed_res {
                Ok(p) => p,
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        if !is_gen_valid(this) {
                            return;
                        }
                        on_done(this, Err(e), cx);
                    });
                    return;
                }
            };
            let keep = this
                .update(cx, |this, _| {
                    if !is_gen_valid(this) {
                        return false;
                    }
                    let keep = still_needed(this);
                    if let Some((_, kind, page)) = request {
                        this.log_pdf_render(
                            kind,
                            page,
                            if keep {
                                "raster_start"
                            } else {
                                "drop_after_parse"
                            },
                        );
                    }
                    keep
                })
                .unwrap_or(false);
            if !keep {
                return;
            }
            let render_parsed = parsed.clone();
            let img_res = cx
                .background_executor()
                .spawn(async move {
                    renderer
                        .render_parsed(&render_parsed, gpui::SvgSize::Size(target_size))
                        .map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if !is_gen_valid(this) {
                    return;
                }
                on_done(this, img_res.map(|img| (parsed, img)), cx);
            });
        })
        .detach();
    }

    fn page_in_visible_buffer(&self, page_usize: usize) -> bool {
        !self.render_suspended
            && (self.total_pages == 0
                || (page_usize + 1 >= self.visible_page_first
                    && page_usize <= self.visible_page_last + 1))
    }

    pub(crate) fn rasterize_parsed_page(
        &mut self,
        page: u16,
        parsed: Arc<gpui::ParsedSvg>,
        cx: &mut Context<Self>,
    ) {
        if self.render_suspended {
            return;
        }
        let page_usize = page as usize;
        let render_gen = self.pdf_service.current_render_generation();
        let (display_w, _) = helpers::page_display_size(
            &self.page_sizes,
            page_usize,
            self.zoom_level,
            self.last_rem_size,
        );
        let target_px = helpers::svg_bucket_px(display_w * self.window_scale_factor * 1.2);
        self.spawn_svg_raster(
            None,
            Some(parsed),
            target_px,
            Some((render_gen, "page", page)),
            cx,
            move |this| this.page_in_visible_buffer(page_usize),
            move |this, res, cx| {
                this.finish_page_raster(page, res, cx);
            },
        );
    }

    fn finish_page_raster(
        &mut self,
        page: u16,
        result: Result<(Arc<gpui::ParsedSvg>, Arc<gpui::RenderImage>), String>,
        cx: &mut Context<Self>,
    ) {
        if self.render_suspended {
            return;
        }
        let page_usize = page as usize;
        self.page_render_requests_pending.remove(&page);
        if !self.page_in_visible_buffer(page_usize) {
            self.log_pdf_render("page", page, "drop_after_raster");
            return;
        }
        match result {
            Ok((parsed, render_img)) => {
                if let Some(slot) = self.page_parsed_svgs.get_mut(page_usize) {
                    *slot = Some(parsed);
                }
                if let Some(slot) = self.page_images.get_mut(page_usize) {
                    *slot = Some(gpui::ImageSource::Render(render_img));
                    self.log_pdf_render("page", page, "stored");
                }
                cx.notify();
            }
            Err(e) => log::error!("page: SVG 光栅化失败 page={page}: {e}"),
        }
    }

    pub(crate) fn on_page_rendered(
        &mut self,
        page: u16,
        svg: Arc<String>,
        _width_pt: f32,
        _height_pt: f32,
        cx: &mut Context<Self>,
    ) {
        if self.render_suspended {
            return;
        }
        let page_usize = page as usize;
        if !self.page_in_visible_buffer(page_usize) {
            self.page_render_requests_pending.remove(&page);
            self.log_pdf_render("page", page, "drop_response");
            return;
        }
        let render_gen = self.pdf_service.current_render_generation();
        let cached = self
            .page_parsed_svgs
            .get(page_usize)
            .and_then(|p| p.clone());
        let (display_w, _) = helpers::page_display_size(
            &self.page_sizes,
            page_usize,
            self.zoom_level,
            self.last_rem_size,
        );
        let target_px = helpers::svg_bucket_px(display_w * self.window_scale_factor * 1.2);
        self.spawn_svg_raster(
            Some(svg),
            cached,
            target_px,
            Some((render_gen, "page", page)),
            cx,
            move |this| this.page_in_visible_buffer(page_usize),
            move |this, res, cx| {
                this.finish_page_raster(page, res, cx);
            },
        );
    }

    pub(crate) fn on_thumbnail_rendered(
        &mut self,
        page: u16,
        svg: Arc<String>,
        _width_pt: f32,
        _height_pt: f32,
        cx: &mut Context<Self>,
    ) {
        if self.render_suspended {
            return;
        }
        let page_usize = page as usize;
        if !self.thumb_render_requests_pending.remove(&page) {
            self.log_pdf_render("thumb", page, "drop_no_pending");
            return;
        }
        self.log_pdf_render("thumb", page, "clear_pending");
        if !thumbnail_response_in_keep_range(
            page_usize,
            self.thumbnail_response_keep_range,
            self.total_pages,
        ) {
            self.log_pdf_render("thumb", page, "drop_response");
            return;
        }
        let render_gen = self.pdf_service.current_render_generation();
        let cached = self
            .page_parsed_svgs
            .get(page_usize)
            .and_then(|p| p.clone());
        let target_px = helpers::svg_bucket_px(250.0 * self.window_scale_factor);
        self.spawn_svg_raster(
            Some(svg),
            cached,
            target_px,
            Some((render_gen, "thumb", page)),
            cx,
            move |this| {
                thumbnail_response_in_keep_range(
                    page_usize,
                    this.thumbnail_response_keep_range,
                    this.total_pages,
                )
            },
            move |this, res, cx| {
                if !thumbnail_response_in_keep_range(
                    page_usize,
                    this.thumbnail_response_keep_range,
                    this.total_pages,
                ) {
                    this.log_pdf_render("thumb", page, "drop_after_raster");
                    return;
                }
                match res {
                    Ok((_, render_img)) => {
                        if let Some(slot) = this.thumbnail_images.get_mut(page_usize) {
                            *slot = Some(gpui::ImageSource::Render(render_img));
                            this.log_pdf_render("thumb", page, "stored");
                        }
                        cx.notify();
                    }
                    Err(e) => log::error!("page: 缩略图 SVG 光栅化失败 page={page}: {e}"),
                }
            },
        );
    }

    pub(crate) fn on_text_extracted(
        &mut self,
        page: u16,
        data: TextPageData,
        cx: &mut Context<Self>,
    ) {
        if let Some(slot) = self.page_text_data.get_mut(page as usize) {
            *slot = Some(Arc::new(data));
        }
        self.find_char_cache.remove(&page);

        // 写入 search_text_storage 并触发增量搜索
        if let Some(ref mut storage) = self.search_text_storage {
            if (page as usize) < storage.len() {
                storage[page as usize] = self
                    .page_text_data
                    .get(page as usize)
                    .and_then(|d| d.clone());
            }

            if let Some(ref state) = self.search_state
                && !state.query.is_empty()
            {
                let query_lower = state.query.to_lowercase();
                let query_chars: Vec<char> = query_lower.chars().collect();
                if !query_chars.is_empty() {
                    let new_matches = self.search_page_single(page, &query_chars);
                    self.merge_search_results(page, new_matches, cx);
                }
            }
        }

        cx.notify();
    }

    /// 计算当前视口落在哪些页面（first, last），含上下各 1 页缓冲。
    /// 在 render() 中由 refresh_page_visibility 调用。
    pub(crate) fn calculate_visible_range(&self, window: &Window) -> (usize, usize) {
        if self.total_pages == 0 {
            return (0, 0);
        }

        let scroll_top = self.list_state.logical_scroll_top();
        let rem_px = f32::from(window.rem_size());
        let toolbar_height = super::super::types::TOOLBAR_HEIGHT_REMS * rem_px;
        let tab_bar_h = self.tab_bar_offset_px;
        let view_height = f32::from(window.viewport_size().height) - tab_bar_h - toolbar_height;

        // 计算 viewport_top_abs：视口顶部在全局坐标中的绝对 Y
        let mut viewport_top_abs = 0.0;
        for i in 0..scroll_top.item_ix {
            viewport_top_abs +=
                super::super::helpers::page_height(&self.page_sizes, i, self.zoom_level, rem_px);
        }
        viewport_top_abs += f32::from(scroll_top.offset_in_item);

        // 遍历页面找到 first_visible 和 last_visible
        let mut acc = 0.0;
        let mut first = self.total_pages - 1;
        let mut last = self.total_pages - 1;

        for i in 0..self.total_pages {
            let h =
                super::super::helpers::page_height(&self.page_sizes, i, self.zoom_level, rem_px);
            if acc + h > viewport_top_abs && first == self.total_pages - 1 {
                first = i;
            }
            if acc + h > viewport_top_abs + view_height {
                last = i;
                break;
            }
            acc += h;
        }

        (first, last)
    }

    /// 与 Worker 共用包含前后缓冲页的保留范围，淘汰范围外的页面数据。
    fn evict_distant_pages(&mut self, range_start: usize, range_end: usize) {
        // Worker 裁剪排队任务或 SVG 解析后提前退出时，都不会回调 finish_page_raster。
        retain_page_requests(
            &mut self.page_render_requests_pending,
            range_start..=range_end,
        );

        for i in 0..self.total_pages {
            if i >= range_start && i <= range_end {
                continue;
            }
            self.page_images[i] = None;
            self.page_parsed_svgs[i] = None;
            self.page_text_data[i] = None;
            self.page_link_data[i] = None;
        }
    }

    /// 对可见范围 [first-1, last+1] 内尚未渲染的页面发送渲染/文本/链接请求。
    pub(crate) fn schedule_page_renders(
        &mut self,
        first: usize,
        last: usize,
        cx: &mut Context<Self>,
    ) {
        if self.render_suspended || self.worker_state != super::super::types::WorkerState::Running {
            return;
        }

        let range_end = (last + 1).min(self.total_pages.saturating_sub(1));
        let rem_px = self.last_rem_size;

        // 视区内的页面先发（上到下），再优先预取下一页，最后预取上一页
        for page in first..=last.min(self.total_pages.saturating_sub(1)) {
            self.ensure_page_data_loaded(page, rem_px, cx);
        }
        // 缓冲：下一页
        if range_end > last {
            self.ensure_page_data_loaded(range_end, rem_px, cx);
        }
        // 缓冲：上一页
        if first > 0 {
            self.ensure_page_data_loaded(first - 1, rem_px, cx);
        }
    }

    /// 对单个页面：若图像/文本/链接缺失，或放大跨越更大的 √2 桶（对齐 NSH：只升不降、原地替换），则调度请求。
    fn ensure_page_data_loaded(&mut self, page: usize, rem_px: f32, cx: &mut Context<Self>) {
        let page_u16 = page as u16;
        let (display_w, display_h) = super::super::helpers::page_display_size(
            &self.page_sizes,
            page,
            self.zoom_level,
            rem_px,
        );
        let target_bucket =
            helpers::svg_bucket_px(display_w.max(display_h) * self.window_scale_factor);
        let current_longest = helpers::image_longest_side(self.page_images[page].as_ref());
        let needs_raster = self.page_images[page].is_none()
            || (self.zoom_changed && target_bucket > current_longest);

        if needs_raster && self.page_render_requests_pending.contains(&page_u16) {
            self.log_pdf_render("page", page_u16, "skip_pending");
        } else if needs_raster {
            self.page_render_requests_pending.insert(page_u16);
            self.log_pdf_render("page", page_u16, "request");
            if let Some(parsed) = self.page_parsed_svgs.get(page).and_then(|p| p.clone()) {
                self.log_pdf_render("page", page_u16, "cached_svg");
                self.rasterize_parsed_page(page_u16, parsed, cx);
            } else {
                self.pdf_service.send_render(page_u16);
            }
        }

        self.load_page_text_with_size(page_u16, display_w, cx);
        self.load_page_links_with_size(page_u16, display_w, display_h, cx);
    }

    /// 统一入口：计算可见范围 → 淘汰远页 → 调度渲染请求。
    pub(crate) fn refresh_page_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.render_suspended {
            return;
        }
        let (first, last) = self.calculate_visible_range(window);
        if first == self.visible_page_first && last == self.visible_page_last && !self.zoom_changed
        {
            return;
        }
        self.visible_page_first = first;
        self.visible_page_last = last;
        let keep_start = first.saturating_sub(1);
        let keep_end = (last + 1).min(self.total_pages.saturating_sub(1));
        self.pdf_service.send_activate_document();
        self.pdf_service
            .send_prune_pages(first, last, keep_start, keep_end);
        self.evict_distant_pages(keep_start, keep_end);
        self.schedule_page_renders(first, last, cx);
        self.zoom_changed = false;
    }

    pub(crate) fn render_list_item(
        &mut self,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page_index = index as u16;
        let zoom = self.zoom_level;
        let rem_size = window.rem_size();

        // 1. 基础逻辑尺寸 (Logical Pixels)
        let rem_px = f32::from(rem_size);
        let (display_width_px, display_height_px) =
            helpers::page_display_size(&self.page_sizes, index, zoom, rem_px);

        // 文本/链接数据懒刷新（display_w 匹配则跳过，不匹配自动重请求）
        self.load_page_text_with_size(page_index, display_width_px, cx);
        self.load_page_links_with_size(page_index, display_width_px, display_height_px, cx);

        if self.annotation_version != self.last_composited_version {
            // 注释版本变化时，需要重新合成所有已渲染的页面
            // 这里简化处理，直接通知刷新
            self.last_composited_version = self.annotation_version;
        }

        let content = {
            if let Some(Some(img_src)) = self.page_images.get(page_index as usize) {
                img(img_src.clone())
                    .id(("pdf-page-img", page_index as usize))
                    .w(px(display_width_px))
                    .h(px(display_height_px))
                    .into_any_element()
            } else {
                // 尚未渲染：纯底色，无占位符
                div()
                    .w(px(display_width_px))
                    .h(px(display_height_px))
                    .bg(cx.theme().background)
                    .into_any_element()
            }
        };

        // 下方注释层（Highlight + Underline — 在 PDF 图像之下，透明区显底色）
        let below_annotation_overlay = self.render_below_annotation_overlay(page_index, window, cx);

        // 上方注释层（Rectangle + rect_in_progress — 在 PDF 图像之上）
        let above_annotation_overlay = self.render_above_annotation_overlay(page_index, window, cx);

        // 链接层
        let link_overlay = if self.read_only_preview {
            None
        } else {
            self.render_link_overlay(page_index, window, cx)
        };

        // 选区层
        let selection_highlight = self.render_selection_highlight(page_index, window, cx);

        // 组合渲染：建立坐标沙盒并设定唯一 ID，规避 GPUI 列表元素复用差分渲染时的图像错置 Bug
        v_flex()
            .id(("pdf-page-item", page_index as usize))
            .w_full()
            .overflow_hidden()
            .items_center()
            .child(
                div()
                    .shadow_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(self.page_color_mode.bg_color())
                    .left(px(self.offset_x))
                    .w(px(display_width_px))
                    .h(px(display_height_px))
                    .child(
                        div()
                            .relative()
                            .overflow_hidden()
                            .size_full()
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    if this.read_only_preview {
                                        return;
                                    }
                                    if let Some((pid, px_x, px_y)) = this.content_to_page_coords(
                                        event.position.x,
                                        event.position.y,
                                        window,
                                    ) && pid == page_index
                                        && let Some(ann_id) = this.hit_test_annotation(
                                            pid,
                                            f32::from(px_x),
                                            f32::from(px_y),
                                            window,
                                        )
                                    {
                                        this.annotation_state.selected_id = Some(ann_id.clone());
                                        let menu = this.build_annotation_context_menu(
                                            &ann_id, false, window, cx,
                                        );
                                        let local_pos = gpui::point(
                                            event.position.x,
                                            px((f32::from(event.position.y)
                                                - this.tab_bar_offset_px)
                                                .max(0.0)),
                                        );
                                        this.annotation_context_menu = Some((local_pos, menu));
                                        cx.notify();
                                        return;
                                    }
                                    // 未命中任何注释 → 清除
                                    this.annotation_state.selected_id = None;
                                    this.annotation_context_menu = None;
                                    cx.notify();
                                }),
                            )
                            .when_some(below_annotation_overlay, |this, a| this.child(a))
                            .when_some(selection_highlight, |this, hl| this.child(hl))
                            .child(content)
                            .when_some(above_annotation_overlay, |this, a| this.child(a))
                            .when_some(link_overlay, |this, hl| this.child(hl))
                            .when_some(
                                self.render_search_highlight(page_index, window, cx),
                                |this, hl| this.child(hl),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_selection_highlight(
        &mut self,
        page_index: u16,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut sp = self.selection_start?;
        let mut ep = self.selection_end?;
        if sp == ep {
            return None;
        }
        if sp.0 > ep.0 || (sp.0 == ep.0 && sp.1 > ep.1) {
            std::mem::swap(&mut sp, &mut ep);
        }

        if page_index < sp.0 || page_index > ep.0 {
            return None;
        }

        let text_data = self.page_text_data.get(page_index as usize)?.as_ref()?;
        let (display_w, _) = helpers::page_display_size(
            &self.page_sizes,
            page_index as usize,
            self.zoom_level,
            f32::from(window.rem_size()),
        );
        let scale = if text_data.display_w > 0.0 {
            display_w / text_data.display_w
        } else {
            1.0
        };
        let start = if page_index == sp.0 { sp.1 } else { 0 };
        let end = if page_index == ep.0 {
            ep.1
        } else {
            text_data.chars.len().saturating_sub(1)
        };

        let blocks = text_data.merge_char_blocks(start, end);
        if blocks.is_empty() {
            return None;
        }

        let highlights: Vec<_> = blocks
            .iter()
            .map(|&(bx, by, b_max_x, b_max_y)| {
                div()
                    .absolute()
                    .left(px(bx * scale))
                    .top(px(by * scale))
                    .w(px((b_max_x - bx) * scale))
                    .h(px(((b_max_y - by) * scale).max(1.0)))
                    .bg(gpui::rgba(0x90CAF966))
                    .rounded(px(2.0))
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .absolute()
                .inset_0()
                .children(highlights)
                .into_any_element(),
        )
    }

    pub(crate) fn render_search_highlight(
        &mut self,
        page_index: u16,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let m = self
            .search_state
            .as_ref()
            .and_then(|s| s.active_match())
            .cloned()?;
        if m.page_index != page_index {
            return None;
        }

        let text_data = self
            .search_text_storage
            .as_ref()
            .and_then(|s| s.get(page_index as usize).and_then(|d| d.as_ref()))?;

        // 计算当前最新的显示宽度
        let rem_px = f32::from(window.rem_size());
        let (display_width_px, _) = helpers::page_display_size(
            &self.page_sizes,
            page_index as usize,
            self.zoom_level,
            rem_px,
        );

        // 计算物理坐标与缓存中坐标的比例关系，进行缩放调整
        let scale_ratio = if text_data.display_w > 0.0 {
            display_width_px / text_data.display_w
        } else {
            1.0
        };

        let blocks = text_data.merge_char_blocks(m.start_char, m.end_char.saturating_sub(1));
        if blocks.is_empty() {
            return None;
        }

        let highlights: Vec<_> = blocks
            .iter()
            .map(|&(bx, by, b_max_x, b_max_y)| {
                // 将原始或缓存中的逻辑像素坐标乘以 scale_ratio 换算至当前真实的缩放物理坐标
                let scaled_x = bx * scale_ratio;
                let scaled_y = by * scale_ratio;
                let scaled_w = (b_max_x - bx) * scale_ratio;
                let scaled_h = (b_max_y - by) * scale_ratio;

                div()
                    .absolute()
                    .left(px(scaled_x))
                    .top(px(scaled_y))
                    .w(px(scaled_w))
                    .h(px(scaled_h.max(1.0)))
                    .bg(gpui::rgba(0xf59e0b70))
                    .rounded(px(2.0))
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .absolute()
                .inset_0()
                .children(highlights)
                .into_any_element(),
        )
    }

    pub(crate) fn collect_annotations_for_page(
        &self,
        page_index: u16,
    ) -> Vec<services::pdf::Annotation> {
        let mut result = Vec::new();
        if let Some(anns) = self.annotation_state.annotations.get(&page_index) {
            for ann in anns {
                if !ann.is_deleted {
                    result.push(ann.clone());
                }
            }
        }
        for anns in self.annotation_state.annotations.values() {
            for ann in anns {
                if !ann.is_deleted
                    && let Some(ref range) = ann.range
                    && range.start_page < page_index
                    && range.end_page_or() >= page_index
                {
                    result.push(ann.clone());
                }
            }
        }
        result
    }

    pub(crate) fn get_annotation_gpui_color(
        color: services::pdf::AnnotationColor,
        kind: &services::pdf::AnnotationKind,
    ) -> gpui::Hsla {
        let alpha: f32 = match kind {
            services::pdf::AnnotationKind::Highlight => 0.376,
            services::pdf::AnnotationKind::Underline => 1.0,
            services::pdf::AnnotationKind::Rectangle { .. } => 1.0,
        };
        let mut hsla = color.to_hsla();
        hsla.a = alpha;
        hsla
    }

    pub(crate) fn create_annotation_element(
        bx: f32,
        by: f32,
        b_max_x: f32,
        b_max_y: f32,
        color: gpui::Hsla,
        kind: &services::pdf::AnnotationKind,
    ) -> AnyElement {
        match kind {
            services::pdf::AnnotationKind::Highlight => div()
                .absolute()
                .left(px(bx))
                .top(px(by))
                .w(px((b_max_x - bx).max(1.0)))
                .h(px((b_max_y - by).max(1.0)))
                .bg(color)
                .rounded(px(2.0))
                .into_any_element(),
            services::pdf::AnnotationKind::Underline => div()
                .absolute()
                .left(px(bx))
                .top(px(b_max_y - 2.0))
                .w(px((b_max_x - bx).max(1.0)))
                .h(px(2.0))
                .bg(color)
                .into_any_element(),
            services::pdf::AnnotationKind::Rectangle { .. } => div()
                .absolute()
                .left(px(bx))
                .top(px(by))
                .w(px((b_max_x - bx).max(1.0)))
                .h(px((b_max_y - by).max(1.0)))
                .border_2()
                .border_color(color)
                .rounded(px(2.0))
                .into_any_element(),
        }
    }

    pub(crate) fn render_below_annotation_overlay(
        &mut self,
        page_index: u16,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let anns = self.collect_annotations_for_page(page_index);
        if anns.is_empty() {
            return None;
        }

        let (display_w, _) = helpers::page_display_size(
            &self.page_sizes,
            page_index as usize,
            self.zoom_level,
            f32::from(window.rem_size()),
        );
        let text_data = self
            .page_text_data
            .get(page_index as usize)
            .and_then(|d| d.as_ref());

        let mut elements: Vec<AnyElement> = Vec::new();

        for ann in &anns {
            let color = Self::get_annotation_gpui_color(ann.color, &ann.kind);
            let is_selected = self
                .annotation_state
                .selected_id
                .as_ref()
                .is_some_and(|id| id == &ann.id);
            match &ann.kind {
                // Highlight 和 Underline 都渲染在 PDF 图像之下
                services::pdf::AnnotationKind::Highlight
                | services::pdf::AnnotationKind::Underline => {
                    if let Some(ref range) = ann.range {
                        if page_index < range.start_page || page_index > range.end_page_or() {
                            continue;
                        }
                        let start = if page_index == range.start_page {
                            range.start_char
                        } else {
                            0
                        };
                        let end = if page_index == range.end_page_or() {
                            range.end_char
                        } else if let Some(td) = text_data {
                            td.chars.len().saturating_sub(1)
                        } else {
                            continue;
                        };
                        if let Some(td) = text_data
                            && start <= end
                            && end < td.chars.len()
                        {
                            let scale = if td.display_w > 0.0 {
                                display_w / td.display_w
                            } else {
                                1.0
                            };
                            let blocks: Vec<_> = td
                                .merge_char_blocks(start, end)
                                .into_iter()
                                .map(|(x0, y0, x1, y1)| {
                                    (x0 * scale, y0 * scale, x1 * scale, y1 * scale)
                                })
                                .collect();
                            let is_highlight =
                                matches!(&ann.kind, services::pdf::AnnotationKind::Highlight);
                            // Highlight 和 Underline 都作为 overlay 元素渲染
                            for block in &blocks {
                                elements.push(Self::create_annotation_element(
                                    block.0, block.1, block.2, block.3, color, &ann.kind,
                                ));
                            }
                            // 选中时在所有字符块外围画一个框（Highlight 和 Underline 都保留）
                            if is_selected {
                                let mut border_color = color;
                                if is_highlight {
                                    border_color.a = 1.0;
                                }
                                if let Some((mx, my, mmx, mmy)) = blocks.iter().fold(
                                    None::<(f32, f32, f32, f32)>,
                                    |acc, &(bx, by, b_max_x, b_max_y)| {
                                        Some(match acc {
                                            Some((x0, y0, x1, y1)) => (
                                                x0.min(bx),
                                                y0.min(by),
                                                x1.max(b_max_x),
                                                y1.max(b_max_y),
                                            ),
                                            None => (bx, by, b_max_x, b_max_y),
                                        })
                                    },
                                ) {
                                    elements.push(
                                        div()
                                            .absolute()
                                            .left(px(mx - 4.0))
                                            .top(px(my - 4.0))
                                            .w(px((mmx - mx + 8.0).max(1.0)))
                                            .h(px((mmy - my + 8.0).max(1.0)))
                                            .border_3()
                                            .border_dashed()
                                            .border_color(border_color)
                                            .rounded(px(2.0))
                                            .into_any_element(),
                                    );
                                }

                                // 选中时在首尾字符块绘制文字扩选把手 (TextStart & TextEnd)
                                let ann_id = ann.id.clone();
                                let handle_color = gpui::black();

                                // 1. 起始位置把手
                                if let Some(first_block) = blocks.first() {
                                    let bx = first_block.0;
                                    let by = first_block.1;
                                    let bh = first_block.3 - first_block.1;

                                    let ann_id_clone = ann_id.clone();
                                    elements.push(
                                        div()
                                            .absolute()
                                            .left(px(bx - 6.0))
                                            .top(px(by - 3.0))
                                            .w(px(12.0))
                                            .h(px(bh + 6.0))
                                            .cursor_col_resize()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                                                    cx.stop_propagation();
                                                    this.is_mouse_down = true;
                                                    this.annotation_drag = Some(crate::pdf::AnnotationDragState {
                                                        annotation_id: ann_id_clone.clone(),
                                                        page: page_index,
                                                        handle: crate::pdf::AnnotationResizeHandle::TextStart,
                                                        start_mouse: event.position,
                                                        start_x: 0.0,
                                                        start_y: 0.0,
                                                        start_w: 0.0,
                                                        start_h: 0.0,
                                                    });
                                                    cx.notify();
                                                }),
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(px(1.0))
                                                    .top(px(-5.0))
                                                    .w(px(10.0))
                                                    .h(px(10.0))
                                                    .bg(handle_color)
                                                    .rounded_full()
                                                    .border_2()
                                                    .border_color(handle_color)
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(px(5.0))
                                                    .top(px(3.0))
                                                    .w(px(2.0))
                                                    .h(px(bh))
                                                    .bg(handle_color)
                                            )
                                            .into_any_element(),
                                    );
                                }

                                // 2. 结束位置把手
                                if let Some(last_block) = blocks.last() {
                                    let b_max_x = last_block.2;
                                    let by = last_block.1;
                                    let bh = last_block.3 - last_block.1;

                                    let ann_id_clone = ann_id.clone();
                                    elements.push(
                                        div()
                                            .absolute()
                                            .left(px(b_max_x - 6.0))
                                            .top(px(by - 3.0))
                                            .w(px(12.0))
                                            .h(px(bh + 6.0))
                                            .cursor_col_resize()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                                                    cx.stop_propagation();
                                                    this.is_mouse_down = true;
                                                    this.annotation_drag = Some(crate::pdf::AnnotationDragState {
                                                        annotation_id: ann_id_clone.clone(),
                                                        page: page_index,
                                                        handle: crate::pdf::AnnotationResizeHandle::TextEnd,
                                                        start_mouse: event.position,
                                                        start_x: 0.0,
                                                        start_y: 0.0,
                                                        start_w: 0.0,
                                                        start_h: 0.0,
                                                    });
                                                    cx.notify();
                                                }),
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(px(1.0))
                                                    .bottom(px(-5.0))
                                                    .w(px(10.0))
                                                    .h(px(10.0))
                                                    .bg(handle_color)
                                                    .rounded_full()
                                                    .border_2()
                                                    .border_color(handle_color)
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(px(5.0))
                                                    .top(px(3.0))
                                                    .w(px(2.0))
                                                    .h(px(bh))
                                                    .bg(handle_color)
                                            )
                                            .into_any_element(),
                                    );
                                }
                            }
                        }
                    }
                }
                services::pdf::AnnotationKind::Rectangle { .. } => {}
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

    pub(crate) fn render_above_annotation_overlay(
        &mut self,
        page_index: u16,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let anns = self.collect_annotations_for_page(page_index);
        if anns.is_empty() && self.rect_in_progress.is_none() {
            return None;
        }

        let rem_px = f32::from(window.rem_size());
        let (display_width_px, display_height_px) = helpers::page_display_size(
            &self.page_sizes,
            page_index as usize,
            self.zoom_level,
            rem_px,
        );

        let mut elements: Vec<AnyElement> = Vec::new();

        for ann in &anns {
            let color = Self::get_annotation_gpui_color(ann.color, &ann.kind);
            let is_selected = self
                .annotation_state
                .selected_id
                .as_ref()
                .is_some_and(|id| id == &ann.id);
            match &ann.kind {
                services::pdf::AnnotationKind::Rectangle { x, y, w, h } => {
                    let (rx_val, ry_val, rw_val, rh_val) = (*x, *y, *w, *h);
                    let rx_px = rx_val * display_width_px;
                    let ry_px = ry_val * display_height_px;
                    let rw_px = rw_val * display_width_px;
                    let rh_px = rh_val * display_height_px;

                    let mut rect = div()
                        .absolute()
                        .left(px(rx_px))
                        .top(px(ry_px))
                        .w(px((rw_px).max(1.0)))
                        .h(px((rh_px).max(1.0)))
                        .rounded(px(2.0))
                        .border_color(color);
                    rect = rect.border_3();
                    if is_selected {
                        rect = rect.border_dashed();
                    }

                    elements.push(rect.into_any_element());

                    if is_selected {
                        let ann_id = ann.id.clone();

                        // 1. 边缘拖拽感应带 (宽度 8px)
                        let sensor_thickness = 8.0;
                        let half_thickness = sensor_thickness / 2.0;

                        // 上边感应带
                        let ann_id_clone = ann_id.clone();
                        elements.push(
                            div()
                                .absolute()
                                .left(px(rx_px))
                                .top(px(ry_px - half_thickness))
                                .w(px(rw_px))
                                .h(px(sensor_thickness))
                                .cursor_row_resize()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |this, event: &MouseDownEvent, _window, cx| {
                                            cx.stop_propagation();
                                            this.is_mouse_down = true;
                                            this.annotation_drag =
                                                Some(crate::pdf::AnnotationDragState {
                                                    annotation_id: ann_id_clone.clone(),
                                                    page: page_index,
                                                    handle: crate::pdf::AnnotationResizeHandle::Top,
                                                    start_mouse: event.position,
                                                    start_x: rx_val,
                                                    start_y: ry_val,
                                                    start_w: rw_val,
                                                    start_h: rh_val,
                                                });
                                            cx.notify();
                                        },
                                    ),
                                )
                                .into_any_element(),
                        );

                        // 下边感应带
                        let ann_id_clone = ann_id.clone();
                        elements.push(
                            div()
                                .absolute()
                                .left(px(rx_px))
                                .top(px(ry_px + rh_px - half_thickness))
                                .w(px(rw_px))
                                .h(px(sensor_thickness))
                                .cursor_row_resize()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |this, event: &MouseDownEvent, _window, cx| {
                                            cx.stop_propagation();
                                            this.is_mouse_down = true;
                                            this.annotation_drag =
                                                Some(crate::pdf::AnnotationDragState {
                                                    annotation_id: ann_id_clone.clone(),
                                                    page: page_index,
                                                    handle:
                                                        crate::pdf::AnnotationResizeHandle::Bottom,
                                                    start_mouse: event.position,
                                                    start_x: rx_val,
                                                    start_y: ry_val,
                                                    start_w: rw_val,
                                                    start_h: rh_val,
                                                });
                                            cx.notify();
                                        },
                                    ),
                                )
                                .into_any_element(),
                        );

                        // 左边感应带
                        let ann_id_clone = ann_id.clone();
                        elements.push(
                            div()
                                .absolute()
                                .left(px(rx_px - half_thickness))
                                .top(px(ry_px))
                                .w(px(sensor_thickness))
                                .h(px(rh_px))
                                .cursor_col_resize()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |this, event: &MouseDownEvent, _window, cx| {
                                            cx.stop_propagation();
                                            this.is_mouse_down = true;
                                            this.annotation_drag =
                                                Some(crate::pdf::AnnotationDragState {
                                                    annotation_id: ann_id_clone.clone(),
                                                    page: page_index,
                                                    handle:
                                                        crate::pdf::AnnotationResizeHandle::Left,
                                                    start_mouse: event.position,
                                                    start_x: rx_val,
                                                    start_y: ry_val,
                                                    start_w: rw_val,
                                                    start_h: rh_val,
                                                });
                                            cx.notify();
                                        },
                                    ),
                                )
                                .into_any_element(),
                        );

                        // 右边感应带
                        let ann_id_clone = ann_id.clone();
                        elements.push(
                            div()
                                .absolute()
                                .left(px(rx_px + rw_px - half_thickness))
                                .top(px(ry_px))
                                .w(px(sensor_thickness))
                                .h(px(rh_px))
                                .cursor_col_resize()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |this, event: &MouseDownEvent, _window, cx| {
                                            cx.stop_propagation();
                                            this.is_mouse_down = true;
                                            this.annotation_drag =
                                                Some(crate::pdf::AnnotationDragState {
                                                    annotation_id: ann_id_clone.clone(),
                                                    page: page_index,
                                                    handle:
                                                        crate::pdf::AnnotationResizeHandle::Right,
                                                    start_mouse: event.position,
                                                    start_x: rx_val,
                                                    start_y: ry_val,
                                                    start_w: rw_val,
                                                    start_h: rh_val,
                                                });
                                            cx.notify();
                                        },
                                    ),
                                )
                                .into_any_element(),
                        );

                        // 2. 四个角上的小控制点手柄
                        let handle_size = 8.0;
                        let offset = handle_size / 2.0;

                        let corners = [
                            (crate::pdf::AnnotationResizeHandle::TopLeft, rx_px, ry_px),
                            (
                                crate::pdf::AnnotationResizeHandle::TopRight,
                                rx_px + rw_px,
                                ry_px,
                            ),
                            (
                                crate::pdf::AnnotationResizeHandle::BottomLeft,
                                rx_px,
                                ry_px + rh_px,
                            ),
                            (
                                crate::pdf::AnnotationResizeHandle::BottomRight,
                                rx_px + rw_px,
                                ry_px + rh_px,
                            ),
                        ];

                        for (handle, hx, hy) in corners {
                            let ann_id_clone = ann_id.clone();
                            elements.push(
                                div()
                                    .absolute()
                                    .left(px(hx - offset))
                                    .top(px(hy - offset))
                                    .w(px(handle_size))
                                    .h(px(handle_size))
                                    .bg(color)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .when(
                                        matches!(
                                            handle,
                                            crate::pdf::AnnotationResizeHandle::TopLeft
                                                | crate::pdf::AnnotationResizeHandle::BottomRight
                                        ),
                                        |d| d.cursor_nwse_resize(),
                                    )
                                    .when(
                                        matches!(
                                            handle,
                                            crate::pdf::AnnotationResizeHandle::TopRight
                                                | crate::pdf::AnnotationResizeHandle::BottomLeft
                                        ),
                                        |d| d.cursor_nesw_resize(),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(
                                            move |this, event: &MouseDownEvent, _window, cx| {
                                                cx.stop_propagation();
                                                this.is_mouse_down = true;
                                                this.annotation_drag =
                                                    Some(crate::pdf::AnnotationDragState {
                                                        annotation_id: ann_id_clone.clone(),
                                                        page: page_index,
                                                        handle,
                                                        start_mouse: event.position,
                                                        start_x: rx_val,
                                                        start_y: ry_val,
                                                        start_w: rw_val,
                                                        start_h: rh_val,
                                                    });
                                                cx.notify();
                                            },
                                        ),
                                    )
                                    .into_any_element(),
                            );
                        }
                    }
                }
                services::pdf::AnnotationKind::Highlight
                | services::pdf::AnnotationKind::Underline => {}
            }
        }

        if let Some((pid, ref bounds)) = self.rect_in_progress
            && pid == page_index
        {
            let color: gpui::Hsla = gpui::rgba(0x4285f460).into();
            let bw = bounds.right() - bounds.left();
            let bh = bounds.bottom() - bounds.top();
            elements.push(
                div()
                    .absolute()
                    .left(px(bounds.left()))
                    .top(px(bounds.top()))
                    .w(px(bw.max(1.0)))
                    .h(px(bh.max(1.0)))
                    .border_3()
                    .border_color(color)
                    .rounded(px(2.0))
                    .into_any_element(),
            );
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

    pub(crate) fn load_page_links_with_size(
        &mut self,
        page_index: u16,
        _display_width_px: f32,
        _display_height_px: f32,
        _cx: &mut Context<Self>,
    ) {
        if self
            .page_link_data
            .get(page_index as usize)
            .is_some_and(Option::is_some)
        {
            return;
        }
        self.pdf_service.send_links(page_index);
    }

    /// 发送主页面文字请求。已有缓存时无需因缩放重新请求。
    pub(crate) fn load_page_text_with_size(
        &mut self,
        page_index: u16,
        _display_width_px: f32,
        _cx: &mut Context<Self>,
    ) {
        if self
            .page_text_data
            .get(page_index as usize)
            .is_some_and(Option::is_some)
        {
            return;
        }
        self.pdf_service.send_text(page_index);
    }

    /// 底层文字请求（缩放无关）。
    pub(crate) fn send_text_request(&mut self, page_index: u16, _display_w: f32, _generation: u64) {
        self.pdf_service.send_text(page_index);
    }

    pub(crate) fn render_link_overlay(
        &mut self,
        page_index: u16,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let links = self.page_link_data.get(page_index as usize)?.as_ref()?;
        if links.is_empty() {
            return None;
        }
        let (display_w, display_h) = helpers::page_display_size(
            &self.page_sizes,
            page_index as usize,
            self.zoom_level,
            f32::from(window.rem_size()),
        );
        let elements: Vec<AnyElement> = links
            .iter()
            .map(|link| {
                let [vx, vy, vw, vh] = link.view_rect;
                div()
                    .absolute()
                    .left(px(vx * display_w))
                    .top(px(vy * display_h))
                    .w(px((vw * display_w).max(1.0)))
                    .h(px((vh * display_h).max(1.0)))
                    .cursor_pointer()
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .absolute()
                .inset_0()
                .children(elements)
                .into_any_element(),
        )
    }

    pub(crate) fn render_main_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view_weak = cx.entity().downgrade();

        div()
            .id("pdf-main-view")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(cx.theme().muted.opacity(0.3))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, _cx| {
                    if this.read_only_preview {
                        return;
                    }
                    if this.overlay_button_clicked {
                        this.overlay_button_clicked = false;
                        return;
                    }
                    this.is_mouse_down = true;
                    this.mouse_down_pos = Some(event.position);

                    if let Some((page_index, start_x, start_y)) =
                        this.content_to_page_coords(event.position.x, event.position.y, window)
                    {
                        this.rect_start_pos =
                            Some((page_index, f32::from(start_x), f32::from(start_y)));
                    } else {
                        this.rect_start_pos = None;
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.read_only_preview {
                    return;
                }
                this.handle_content_mouse_move(event, window, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    if this.read_only_preview {
                        return;
                    }
                    this.handle_content_mouse_up(event.position, window, cx);
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                if this.is_mouse_down {
                    return;
                }
                match event.delta {
                    gpui::ScrollDelta::Pixels(p) => {
                        this.apply_horizontal_scroll(f32::from(p.x), window);
                        cx.notify();
                    }
                    gpui::ScrollDelta::Lines(l) => {
                        this.apply_horizontal_scroll(l.x * 20.0, window);
                        cx.notify();
                    }
                    gpui::ScrollDelta::Pages(p) => {
                        this.apply_horizontal_scroll(
                            p.x * f32::from(window.viewport_size().width),
                            window,
                        );
                        cx.notify();
                    }
                }
            }))
            .child(
                // 页面列表
                div()
                    .size_full()
                    .child(
                        gpui::list(self.list_state.clone(), move |ix, _win, cx| {
                            view_weak
                                .update(cx, |this, cx| this.render_list_item(ix, _win, cx))
                                .unwrap_or_else(|_| div().into_any_element())
                        })
                        .size_full(),
                    )
                    // 滚动条占位
                    .child(self.render_scrollbar(window, cx)),
            )
            // PiP 图钉（放在 main_view div 内，坐标与页面列表一致）
            .when_some(self.render_pip_pins(window, cx), |this, pins| {
                this.child(pins)
            })
    }
}

#[cfg(test)]
mod page_request_tests {
    #[test]
    fn rapid_thumbnail_scroll_back_can_retry_before_cache_eviction() {
        let mut pending = std::collections::HashSet::from([0, 1, 2, 3]);
        super::retain_page_requests(&mut pending, 9..=13);
        pending.extend(9..=13);
        super::retain_page_requests(&mut pending, 0..=3);
        assert!(pending.is_empty());
        assert!(pending.insert(1));
        assert!(!pending.insert(1));
    }

    #[test]
    fn revisiting_evicted_page_allows_retry_and_keeps_buffered_requests() {
        let mut pending = std::collections::HashSet::from([1, 2, 3, 4, 5]);
        super::retain_page_requests(&mut pending, 2..=4);
        assert_eq!(pending, std::collections::HashSet::from([2, 3, 4]));
        super::retain_page_requests(&mut pending, 0..=2);
        assert!(pending.insert(1));
        assert!(!pending.insert(2));
    }
}

#[cfg(test)]
mod thumbnail_response_tests {
    use super::thumbnail_response_in_keep_range;

    #[test]
    fn layout_union_keeps_old_in_flight_response() {
        assert!(thumbnail_response_in_keep_range(15, (9, 16), 30));
    }

    #[test]
    fn stable_eviction_drops_response_outside_keep_range() {
        assert!(!thumbnail_response_in_keep_range(15, (9, 13), 30));
    }

    #[test]
    fn empty_document_has_no_invalid_response() {
        assert!(thumbnail_response_in_keep_range(99, (0, 0), 0));
    }
}
