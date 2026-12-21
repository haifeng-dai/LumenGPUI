use gpui::prelude::*;
use gpui::{Context, ListAlignment, ListState, px};
use services::pdf::{AnnotationState, PdfInitialState, PdfReaderDelegate, PdfService};

use i18n::Language;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use super::*;

impl super::PdfReaderView {
    pub fn new(
        service: Arc<PdfService>,
        delegate: Option<Arc<dyn PdfReaderDelegate>>,
        document_id: String,
        document_path: PathBuf,
        _cx: &mut Context<Self>,
    ) -> Self {
        let list_state = ListState::new(0, ListAlignment::Top, px(1000.0));
        let thumbnail_list_state = ListState::new(0, ListAlignment::Top, px(600.0));

        let initial_state = if let Some(ref d) = delegate {
            d.get_initial_state(document_id.clone())
        } else {
            PdfInitialState::default()
        };

        let global_ui = if _cx.has_global::<GlobalPdfUiState>() {
            Some(_cx.global::<GlobalPdfUiState>().clone())
        } else {
            None
        };

        let use_zoom = global_ui
            .as_ref()
            .map(|g| g.zoom_level)
            .unwrap_or(initial_state.zoom_level);
        let use_fit_to_width = global_ui
            .as_ref()
            .map(|g| g.fit_to_width)
            .unwrap_or(initial_state.fit_to_width);
        let use_is_left_sidebar_open = global_ui
            .as_ref()
            .map(|g| g.is_left_sidebar_open)
            .unwrap_or(initial_state.is_left_sidebar_open);
        let use_is_right_sidebar_open = global_ui
            .as_ref()
            .map(|g| g.is_right_sidebar_open)
            .unwrap_or(initial_state.is_right_sidebar_open);
        let use_left_sidebar_width = global_ui
            .as_ref()
            .map(|g| g.left_sidebar_width)
            .unwrap_or(initial_state.left_sidebar_width);
        let use_right_sidebar_width = global_ui
            .as_ref()
            .map(|g| g.right_sidebar_width)
            .unwrap_or(initial_state.right_sidebar_width);
        let use_auto_translate = global_ui
            .as_ref()
            .map(|g| g.auto_translate)
            .unwrap_or(initial_state.auto_translate);

        let language = delegate
            .as_ref()
            .map(|d| d.current_language())
            .unwrap_or(Language::ZhCn);

        let initial_page_color_mode = if let Some(d) = &delegate {
            match d.get_page_color_mode().as_str() {
                "sepia" => PageColorMode::Sepia,
                "eyeprotect" => PageColorMode::EyeProtect,
                _ => PageColorMode::White,
            }
        } else {
            PageColorMode::White
        };

        let view_instance = Self {
            pdf_service: service,
            delegate,
            document_id: document_id.clone(),
            document_path,
            document_title: document_id,
            current_page: initial_state.page_index,
            current_offset_y: initial_state.offset_y,
            link_navigation_history: Vec::new(),
            link_navigation_forward: Vec::new(),
            total_pages: 0,
            page_sizes: Vec::new(),

            zoom_level: if use_zoom > 0.1 { use_zoom } else { 1.0 },
            list_state,
            worker_state: WorkerState::Loading,
            last_rem_size: 16.0,
            window_scale_factor: 1.0,
            last_render_scale_factor: 0.0,
            last_zoom_level: if use_zoom > 0.1 { use_zoom } else { 1.0 },
            fit_to_width_mode: use_fit_to_width,
            initial_state: initial_state.clone(),
            is_restoring: true,

            language,

            // 页面数据初始化（文档加载后会重置）
            page_images: Vec::new(),
            page_parsed_svgs: Vec::new(),
            page_text_data: Vec::new(),
            page_link_data: Vec::new(),
            thumbnail_images: Vec::new(),
            thumbnail_text_data: Vec::new(),
            thumbnail_text_requests_pending: HashSet::new(),

            // 页面可见性管理
            visible_page_first: 0,
            visible_page_last: 0,
            page_render_requests_pending: HashSet::new(),
            render_suspended: false,
            // 缩略图可见性管理
            visible_thumb_first: 0,
            visible_thumb_last: 0,
            thumb_render_requests_pending: HashSet::new(),
            thumbnail_layout_refresh_pending: true,
            is_resizing_left_sidebar: false,
            thumbnail_eviction_pending: false,
            thumbnail_layout_width: -1.0,
            thumbnail_layout_height: -1.0,
            thumbnail_response_keep_range: (0, 0),
            find_char_cache: HashMap::new(),

            is_mouse_down: false,
            mouse_down_pos: None,
            is_selecting: false,
            is_panning: false,
            offset_x: 0.0,
            selection_start: None,
            selection_end: None,
            selected_text: None,
            rect_in_progress: None,
            rect_start_pos: None,

            is_dragging_scrollbar: false,
            drag_offset: 0.0,
            is_dragging_thumbnail_scrollbar: false,
            thumbnail_drag_offset: 0.0,

            is_left_sidebar_open: use_is_left_sidebar_open,
            active_left_sidebar_tab: LeftSidebarTab::Thumbnails,
            thumbnail_list_state,
            selected_thumbnails: HashSet::new(),
            last_anchor_page: None,
            is_right_sidebar_open: use_is_right_sidebar_open,
            active_right_sidebar_tab: RightSidebarTab::Translation,
            translation_result: None,
            translation_original_expanded: initial_state.translation_original_expanded,
            translation_font_size: initial_state.translation_font_size,
            auto_translate: use_auto_translate,
            append_translation_mode: false,
            copied_translation_original: false,
            copied_translation_result: false,
            translation_engine_select: None,
            translation_engine_select_sub: None,

            preferred_left_sidebar_width: if use_left_sidebar_width > 0.0 {
                use_left_sidebar_width
            } else {
                DEFAULT_LEFT_SIDEBAR_WIDTH
            },
            preferred_right_sidebar_width: if use_right_sidebar_width > 0.0 {
                use_right_sidebar_width
            } else {
                DEFAULT_RIGHT_SIDEBAR_WIDTH
            },
            left_sidebar_width: px(if use_left_sidebar_width > 0.0 {
                use_left_sidebar_width
            } else {
                DEFAULT_LEFT_SIDEBAR_WIDTH
            }),
            right_sidebar_width: px(if use_right_sidebar_width > 0.0 {
                use_right_sidebar_width
            } else {
                DEFAULT_RIGHT_SIDEBAR_WIDTH
            }),
            last_content_width: 0.0,
            programmatic_scroll: false,
            state_save_dirty: false,
            state_save_scheduled: false,
            annotation_state: AnnotationState::default(),
            annotation_version: 0,
            last_composited_version: 0,

            focus_handle: _cx.focus_handle(),
            focus_pending: true,
            focus_guard: None,

            outlines: None,
            expanded_outlines: std::collections::HashSet::new(),
            note_input_state: None,
            note_input_sub: None,
            overlay_button_clicked: false,

            editing_note_sidebar_id: None,
            editing_note_sidebar_input: None,
            editing_note_sidebar_sub: None,

            search_state: None,
            search_input_state: None,
            search_input_sub: None,
            search_list_state: None,
            search_list_sub: None,
            search_text_storage: None,
            search_content_height: 0.0,

            notes_cache: Vec::new(),
            editing_note_index: None,
            edit_note_title: None,
            edit_note_content: None,
            summary_task: None,
            is_generating_summary: false,
            last_ai_summary_note_id: None,
            expanded_notes: std::collections::HashSet::new(),

            chat_sessions: Vec::new(),
            active_chat_session_id: None,
            chat_creating: false,
            chat_create_title: None,
            chat_create_prompt: None,
            chat_session_view: None,

            pins: Vec::new(),
            dragging_pin: None,
            resizing_pin: None,
            pin_context_menu: None,
            annotation_context_menu: None,
            thumbnail_context_menu: None,
            annotation_toolbar_menu: None,
            zoom_menu: None,
            annotation_drag: None,
            page_color_mode: initial_page_color_mode,
            zoom_changed: false,
            tab_bar_offset_px: 0.0,
            hide_toolbar: false,
            hide_sidebars: false,
            read_only_preview: false,
        };

        if !_cx.has_global::<GlobalPdfUiState>() {
            _cx.set_global(GlobalPdfUiState {
                zoom_level: use_zoom,
                fit_to_width: use_fit_to_width,
                is_left_sidebar_open: use_is_left_sidebar_open,
                is_right_sidebar_open: use_is_right_sidebar_open,
                left_sidebar_width: use_left_sidebar_width,
                right_sidebar_width: use_right_sidebar_width,
                auto_translate: use_auto_translate,
            });
        }

        _cx.observe_global::<GlobalPdfUiState>(|this, cx| {
            let global = cx.global::<GlobalPdfUiState>();
            let mut changed = false;

            if (this.zoom_level - global.zoom_level).abs() > 0.001 {
                this.zoom_level = global.zoom_level;
                this.find_char_cache.clear();
                this.page_render_requests_pending.clear();
                this.zoom_changed = true;
                this.search_state = None;
                this.programmatic_scroll = true;
                changed = true;
            }
            if this.fit_to_width_mode != global.fit_to_width {
                this.fit_to_width_mode = global.fit_to_width;
                changed = true;
            }
            if this.is_left_sidebar_open != global.is_left_sidebar_open {
                this.is_left_sidebar_open = global.is_left_sidebar_open;
                changed = true;
            }
            if this.is_right_sidebar_open != global.is_right_sidebar_open {
                this.is_right_sidebar_open = global.is_right_sidebar_open;
                changed = true;
            }
            if (f32::from(this.left_sidebar_width) - global.left_sidebar_width).abs() > 0.1 {
                this.left_sidebar_width = px(global.left_sidebar_width);
                this.preferred_left_sidebar_width = global.left_sidebar_width;
                changed = true;
            }
            if (f32::from(this.right_sidebar_width) - global.right_sidebar_width).abs() > 0.1 {
                this.right_sidebar_width = px(global.right_sidebar_width);
                this.preferred_right_sidebar_width = global.right_sidebar_width;
                changed = true;
            }
            if this.auto_translate != global.auto_translate {
                this.auto_translate = global.auto_translate;
                changed = true;
            }

            if changed {
                cx.notify();
            }
        })
        .detach();

        _cx.observe_global::<crate::app_state::config::ConfigStore>(|_, cx| {
            cx.notify();
        })
        .detach();

        view_instance
    }

    pub(crate) fn request_reader_focus(
        &mut self,
        guard: Option<(u64, Arc<std::sync::atomic::AtomicU64>)>,
    ) {
        self.focus_pending = true;
        self.focus_guard = guard;
    }

    pub(crate) fn retry_document(&mut self, cx: &mut Context<Self>) {
        self.worker_state = WorkerState::Loading;
        self.pdf_service.send_sizes();
        cx.notify();
    }

    pub fn set_tab_bar_offset_px(&mut self, px: f32) {
        self.tab_bar_offset_px = px;
    }

    pub fn set_document_title(&mut self, title: String) {
        self.document_title = title;
    }

    pub(crate) fn set_page_color_mode(&mut self, mode: PageColorMode, cx: &mut Context<Self>) {
        if self.page_color_mode == mode {
            return;
        }
        self.page_color_mode = mode;

        if let Some(d) = &self.delegate {
            let mode_str = match self.page_color_mode {
                PageColorMode::White => "white",
                PageColorMode::Sepia => "sepia",
                PageColorMode::EyeProtect => "eyeprotect",
            };
            d.set_page_color_mode(mode_str.to_string());
        }

        // 背景色通过 div bg() 自动生效，无需清缓存或重渲染
        cx.notify();
    }

    /// 幂等暂停渲染：递增服务渲染代次、补保存阅读进度、释放可重建的本地与共享渲染缓存，
    /// 保留实体、页码、缩放、侧栏、草稿、文本、链接、批注、翻译与 AI 会话。
    pub(crate) fn suspend_render(&mut self, cx: &mut Context<Self>) {
        if self.render_suspended {
            return;
        }
        self.render_suspended = true;
        self.save_current_state(Some(cx));
        self.pdf_service.send_suspend_render();
        self.page_images.fill(None);
        self.page_parsed_svgs.fill(None);
        self.thumbnail_images.fill(None);
        self.page_render_requests_pending.clear();
        self.thumb_render_requests_pending.clear();
        self.visible_page_first = usize::MAX;
        self.visible_page_last = 0;
        self.visible_thumb_first = usize::MAX;
        self.visible_thumb_last = 0;
        self.thumbnail_response_keep_range = (0, 0);
        self.thumbnail_eviction_pending = false;
        self.thumbnail_layout_refresh_pending = false;
    }

    /// 幂等恢复渲染：先向 Worker 发送 ResumeRender，再解除暂停并失效可见区哨兵值，
    /// 无需滚动或重建实体即可按当前视口重新绘制。
    pub(crate) fn resume_render(&mut self, cx: &mut Context<Self>) {
        if !self.render_suspended {
            return;
        }
        self.pdf_service.send_resume_render();
        self.render_suspended = false;
        self.visible_page_first = usize::MAX;
        self.visible_page_last = 0;
        self.visible_thumb_first = usize::MAX;
        self.visible_thumb_last = 0;
        self.thumbnail_response_keep_range = (0, 0);
        self.thumbnail_layout_refresh_pending = true;
        self.thumbnail_layout_width = -1.0;
        self.thumbnail_layout_height = -1.0;
        self.zoom_changed = true;
        cx.notify();
    }

    // ─── 缩略图多选 ─────────────────────────────────────────
}
