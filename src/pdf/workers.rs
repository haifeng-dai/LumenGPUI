use gpui::{AsyncApp, Context, WeakEntity};
use i18n::I18nKey;
use log::{debug, error, info};
use services::pdf::Annotation;
use services::pdf::worker::{JobKind, RenderOutput, RenderResult};
use std::collections::HashMap;
use std::sync::Arc;

use super::*;

impl super::PdfReaderView {
    pub fn init_workers(
        &mut self,
        mut response_rx: tokio::sync::mpsc::UnboundedReceiver<RenderResult>,
        cx: &mut Context<Self>,
    ) {
        let doc_id = self.pdf_service.get_doc_id();
        info!("PDF View: 启动工作线程响应监听，文档 {doc_id}");
        cx.spawn(move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let cx = cx.clone();
            async move {
                while let Some((job, outcome)) = response_rx.recv().await {
                    cx.update(|cx| {
                        let _ = this.update(cx, |this, cx| {
                            if job.epoch != this.pdf_service.current_epoch()
                                && !matches!(
                                    job.kind,
                                    JobKind::DeletePages(_) | JobKind::ExtractPages(_, _)
                                )
                            {
                                return;
                            }
                            match outcome {
                                Ok(RenderOutput::Document { sizes, .. }) => {
                                    let page_count = sizes.len();
                                    info!(
                                        "PDF View: 文档已加载, ID: {doc_id}, 共 {page_count} 页"
                                    );
                                    this.total_pages = page_count;
                                    this.current_page = usize::from(this.current_page)
                                        .min(page_count.saturating_sub(1))
                                        as u16;
                                    let restored_page = usize::from(this.initial_state.page_index)
                                        .min(page_count.saturating_sub(1))
                                        as u16;
                                    if restored_page != this.initial_state.page_index {
                                        this.initial_state.offset_y = 0.0;
                                    }
                                    this.initial_state.page_index = restored_page;
                                    this.page_sizes = sizes;
                                    this.worker_state = WorkerState::Running;
                                    this.link_navigation_history.clear();
                                    this.link_navigation_forward.clear();
                                    this.list_state.reset(page_count);
                                    this.thumbnail_list_state.reset(page_count);
                                    this.is_restoring = true;

                                    this.page_images = vec![None; page_count];
                                    this.page_parsed_svgs = vec![None; page_count];
                                    this.page_text_data = vec![None; page_count];
                                    this.page_link_data = vec![None; page_count];
                                    this.thumbnail_images = vec![None; page_count];
                                    this.thumbnail_text_data = vec![None; page_count];
                                    this.thumbnail_text_requests_pending.clear();
                                    this.visible_page_first = usize::MAX;
                                    this.visible_page_last = 0;
                                    this.page_render_requests_pending.clear();
                                    this.visible_thumb_first = usize::MAX;
                                    this.visible_thumb_last = 0;
                                    this.thumb_render_requests_pending.clear();
                                    this.thumbnail_layout_refresh_pending = true;
                                    this.thumbnail_eviction_pending = false;
                                    this.thumbnail_layout_width = -1.0;
                                    this.thumbnail_layout_height = -1.0;
                                    this.thumbnail_response_keep_range = (0, 0);

                                    this.pdf_service.send_navigation();

                                    if let Some(delegate) = &this.delegate {
                                        let annotations =
                                            delegate.load_annotations(&this.document_id);
                                        let mut page_map: HashMap<u16, Vec<Annotation>> =
                                            HashMap::new();
                                        for ann in annotations {
                                            if this.read_only_preview
                                                && !matches!(
                                                    &ann.kind,
                                                    &services::pdf::AnnotationKind::Highlight
                                                        | &services::pdf::AnnotationKind::Rectangle { .. }
                                                )
                                            {
                                                continue;
                                            }
                                            page_map.entry(ann.page).or_default().push(ann);
                                        }
                                        this.annotation_state.annotations = page_map;
                                    }
                                    cx.notify();
                                }
                                Ok(RenderOutput::Page { page, rendered, .. }) => {
                                    let kind = if matches!(job.kind, JobKind::Thumb(_)) { "thumb" } else { "page" };
                                    if this.render_suspended
                                        || job.render_generation
                                            != this.pdf_service.current_render_generation()
                                    {
                                        this.log_pdf_render(kind, page as u16, "drop_stale_response");
                                        return;
                                    }
                                    let page_u16 = page as u16;
                                    this.log_pdf_render(kind, page_u16, "response");
                                    if matches!(job.kind, JobKind::Thumb(_)) {
                                        this.on_thumbnail_rendered(
                                            page_u16,
                                            rendered.svg,
                                            rendered.width,
                                            rendered.height,
                                            cx,
                                        );
                                    } else {
                                        this.on_page_rendered(
                                            page_u16,
                                            rendered.svg,
                                            rendered.width,
                                            rendered.height,
                                            cx,
                                        );
                                    }
                                }
                                Ok(RenderOutput::Links { page, links, .. }) => {
                                    if let Some(slot) = this.page_link_data.get_mut(page) {
                                        *slot = Some(Arc::new(links));
                                    }
                                    cx.notify();
                                }
                                Ok(RenderOutput::Text { page, text, .. }) => {
                                    let page_u16 = page as u16;
                                    let data = services::pdf::TextPageData::from_page_text(&text);
                                    if this.thumbnail_text_requests_pending.remove(&page_u16)
                                        && let Some(slot) =
                                            this.thumbnail_text_data.get_mut(page)
                                    {
                                        *slot = Some(Arc::new(data.clone()));
                                    }
                                    this.on_text_extracted(page_u16, data, cx);
                                }
                                Ok(RenderOutput::PinSvg {
                                    pin_id,
                                    svg,
                                    natural_width,
                                    natural_height,
                                    ..
                                }) => {
                                    debug!(
                                        "mod: 收到 Pin SVG pin_id={pin_id}, {natural_width:.1}x{natural_height:.1} pt"
                                    );
                                    if let Some(pending_scale) = this
                                        .pins
                                        .iter()
                                        .find(|p| p.id == pin_id)
                                        .map(|p| p.pending_scale)
                                    {
                                        let target_px = crate::pdf::helpers::svg_bucket_px(
                                            natural_width * pending_scale,
                                        );
                                        let pin_id_check = pin_id.clone();
                                        this.spawn_svg_raster(
                                            Some(svg),
                                            None,
                                            target_px,
                                            None,
                                            cx,
                                            move |this| {
                                                this.pins.iter().any(|p| p.id == pin_id_check)
                                            },
                                            move |this, res, cx| {
                                                if let Some(pin) =
                                                    this.pins.iter_mut().find(|p| p.id == pin_id)
                                                {
                                                    pin.rendered_scale = pending_scale;
                                                    pin.render_pending = false;
                                                    match res {
                                                        Ok((_, img)) => {
                                                            pin.image_source = Some(
                                                                gpui::ImageSource::Render(img),
                                                            );
                                                        }
                                                        Err(e) => error!(
                                                            "Pin SVG 光栅化失败 pin_id={pin_id}: {e}"
                                                        ),
                                                    }
                                                    cx.notify();
                                                }
                                            },
                                        );
                                    }
                                }
                                Ok(RenderOutput::Navigation { mut nav, .. }) => {
                                    let unnamed = i18n::t(I18nKey::UnnamedBookmark, this.language);
                                    for entry in &mut nav.outline {
                                        if entry.title == "未命名书签" {
                                            entry.title = unnamed.to_string();
                                        }
                                    }
                                    this.outlines = Some(nav.outline);
                                    cx.notify();
                                }
                                Ok(RenderOutput::PagesDeleted {
                                    pages: deleted_pages,
                                    ..
                                }) => {
                                    for deleted_page in &deleted_pages {
                                        let idx = *deleted_page as usize;
                                        if idx < this.page_sizes.len() {
                                            this.page_sizes.remove(idx);
                                        }
                                        if idx < this.page_images.len() {
                                            this.page_images.remove(idx);
                                            this.page_parsed_svgs.remove(idx);
                                            this.page_text_data.remove(idx);
                                            this.page_link_data.remove(idx);
                                            this.thumbnail_images.remove(idx);
                                            this.thumbnail_text_data.remove(idx);
                                        }
                                    }
                                    let page_count = this.page_sizes.len();
                                    this.total_pages = page_count;
                                    this.link_navigation_history.clear();
                                    this.link_navigation_forward.clear();
                                    this.list_state.reset(page_count);
                                    this.thumbnail_list_state.reset(page_count);
                                    this.thumbnail_text_requests_pending.clear();
                                    this.visible_page_first = usize::MAX;
                                    this.visible_page_last = 0;
                                    this.page_render_requests_pending.clear();
                                    this.visible_thumb_first = usize::MAX;
                                    this.visible_thumb_last = 0;
                                    this.thumb_render_requests_pending.clear();
                                    this.thumbnail_layout_refresh_pending = true;
                                    this.thumbnail_eviction_pending = false;
                                    this.thumbnail_layout_width = -1.0;
                                    this.thumbnail_layout_height = -1.0;
                                    this.thumbnail_response_keep_range = (0, 0);

                                    let target_page = (this.current_page as usize)
                                        .min(page_count.saturating_sub(1));
                                    this.list_state.scroll_to(gpui::ListOffset {
                                        item_ix: target_page,
                                        offset_in_item: gpui::px(0.0),
                                    });
                                    this.thumbnail_list_state.scroll_to(gpui::ListOffset {
                                        item_ix: target_page,
                                        offset_in_item: gpui::px(0.0),
                                    });
                                    this.current_page = target_page as u16;
                                    this.current_offset_y = 0.0;

                                    for deleted_page in deleted_pages {
                                        this.annotation_state.annotations.remove(&deleted_page);
                                        let mut new_annotations = HashMap::new();
                                        for (page, mut anns) in
                                            this.annotation_state.annotations.drain()
                                        {
                                            if page < deleted_page {
                                                new_annotations.insert(page, anns);
                                            } else if page > deleted_page {
                                                for ann in &mut anns {
                                                    ann.page = page - 1;
                                                }
                                                new_annotations.insert(page - 1, anns);
                                            }
                                        }
                                        this.annotation_state.annotations = new_annotations;
                                    }
                                    cx.notify();
                                }
                                Ok(RenderOutput::PagesExtracted { .. }) => {}
                                Err(e) => {
                                    match job.kind {
                                        JobKind::Page(p) => {
                                            if !this.render_suspended
                                                && job.render_generation
                                                    == this.pdf_service.current_render_generation()
                                            {
                                                this.page_render_requests_pending.remove(&(p as u16));
                                            } else {
                                                return;
                                            }
                                        }
                                        JobKind::Thumb(p) => {
                                            if !this.render_suspended
                                                && job.render_generation
                                                    == this.pdf_service.current_render_generation()
                                            {
                                                this.thumb_render_requests_pending.remove(&(p as u16));
                                            } else {
                                                return;
                                            }
                                        }
                                        _ => {}
                                    }
                                    error!("PDF Worker 错误 {:?}: {e}", job.kind);
                                    if matches!(job.kind, JobKind::Sizes | JobKind::DeletePages(_))
                                    {
                                        this.worker_state = WorkerState::Failed(e);
                                        this.is_restoring = false;
                                        cx.notify();
                                    }
                                }
                            }
                        });
                    });
                }
                info!("PDF View: 工作线程响应监听结束，文档 {doc_id}");
            }
        })
        .detach();
    }
}
