//! Thin adapter bridging `services::pdf::PdfService` to the shared
//! `pdf_service` crate (Hayro SVG rendering, bounded LRU caches,
//! prune barriers, and fair anti-starvation scheduling).

use log::{error, info};
use pdf_service::worker::{JobKind, RenderJob, RenderOutput, RenderResult};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use crate::pdf::{LinkInfo, LinkPageData, LinkTarget, OutlineItem, TextChar, TextPageData};

// ─── Public Messages (preserved for src/pdf/) ────────────────

#[derive(Debug)]
pub enum PdfRequest {
    OpenDocument {
        doc_id: u32,
        path: PathBuf,
        tx: tokio::sync::mpsc::UnboundedSender<PdfResponse>,
    },
    RenderPage {
        doc_id: u32,
        page: u16,
        scale: f32,
        generation: u64,
    },
    RenderThumbnail {
        doc_id: u32,
        page: u16,
        max_size: f32,
        generation: u64,
    },
    ExtractLinks {
        doc_id: u32,
        page: u16,
        display_w: f32,
        display_h: f32,
        generation: u64,
    },
    ExtractText {
        doc_id: u32,
        page: u16,
        display_w: f32,
        display_h: f32,
        generation: u64,
    },
    RenderPin {
        doc_id: u32,
        page: u16,
        pin_id: String,
        bbox: (f32, f32, f32, f32),
        zoom: f32,
    },
    PrunePages {
        doc_id: u32,
        first: usize,
        last: usize,
        keep_start: usize,
        keep_end: usize,
    },
    PruneThumbs {
        doc_id: u32,
        first: usize,
        last: usize,
        keep_start: usize,
        keep_end: usize,
    },
    ActivateDocument {
        doc_id: u32,
    },
    CloseDocument {
        doc_id: u32,
    },
    DeletePages {
        doc_id: u32,
        pages: Vec<u16>,
    },
    ExtractPages {
        doc_id: u32,
        pages: Vec<u16>,
        dest_path: PathBuf,
    },
    Shutdown,
}

#[derive(Debug)]
pub enum PdfResponse {
    DocumentLoaded {
        doc_id: u32,
        page_count: usize,
        page_sizes: Vec<(f32, f32)>,
    },
    PageRendered {
        page: u16,
        generation: u64,
        svg: Arc<String>,
        width_pt: f32,
        height_pt: f32,
    },
    ThumbnailRendered {
        page: u16,
        generation: u64,
        svg: Arc<String>,
        width_pt: f32,
        height_pt: f32,
    },
    TextExtracted {
        page: u16,
        generation: u64,
        data: TextPageData,
    },
    LinksExtracted {
        page: u16,
        generation: u64,
        data: LinkPageData,
    },
    PinRendered {
        pin_id: String,
        svg: Arc<String>,
        width_pt: f32,
        height_pt: f32,
    },
    OutlineExtracted {
        doc_id: u32,
        outlines: Vec<OutlineItem>,
    },
    DocumentModified {
        doc_id: u32,
        page_count: usize,
        page_sizes: Vec<(f32, f32)>,
        deleted_pages: Vec<u16>,
    },
    FatalError(String),
}

// ─── Bridge State ────────────────────────────────────────────

struct DocEntry {
    path: String,
    tx: tokio::sync::mpsc::UnboundedSender<PdfResponse>,
    sizes: Vec<(f32, f32)>,
    epoch: u64,
}

#[derive(Default)]
struct BridgeState {
    docs_by_id: HashMap<u32, DocEntry>,
    doc_id_by_path: HashMap<String, u32>,
    next_epoch: u64,
    /// Per-(doc_id, page) pending display size & generation metadata.
    text_meta: HashMap<(u32, u16), (f32, f32, u64)>,
    link_meta: HashMap<(u32, u16), (f32, f32, u64)>,
    page_gen: HashMap<(u32, u16), u64>,
    thumb_gen: HashMap<(u32, u16), u64>,
}

impl BridgeState {
    fn alloc_epoch(&mut self) -> u64 {
        self.next_epoch = self.next_epoch.wrapping_add(1).max(1);
        self.next_epoch
    }
}

pub struct PdfTaskQueue {
    worker_tx: Sender<RenderJob>,
    state: Arc<Mutex<BridgeState>>,
}

pub fn get_global_pdf_queue() -> Arc<PdfTaskQueue> {
    static GLOBAL_QUEUE: OnceLock<Arc<PdfTaskQueue>> = OnceLock::new();
    GLOBAL_QUEUE
        .get_or_init(|| {
            let (results_tx, mut results_rx) =
                tokio::sync::mpsc::unbounded_channel::<RenderResult>();
            let (worker_tx, _thread) = pdf_service::worker::start(results_tx);
            let state = Arc::new(Mutex::new(BridgeState::default()));
            let bridge_state = Arc::clone(&state);
            let worker_tx_for_bridge = worker_tx.clone();
            thread::Builder::new()
                .name("lumen-pdf-bridge".into())
                .spawn(move || {
                    while let Some(result) = results_rx.blocking_recv() {
                        dispatch_result(&bridge_state, &worker_tx_for_bridge, result);
                    }
                })
                .expect("failed to start PDF bridge thread");
            Arc::new(PdfTaskQueue { worker_tx, state })
        })
        .clone()
}

impl PdfTaskQueue {
    pub fn push(&self, req: PdfRequest) {
        let mut st = self.state.lock().unwrap();
        match req {
            PdfRequest::OpenDocument { doc_id, path, tx } => {
                let path_key = match super::pdf_path_key(&path) {
                    Ok(key) => key,
                    Err(error) => {
                        let _ = tx.send(PdfResponse::FatalError(format!(
                            "Cannot resolve PDF path: {error}"
                        )));
                        return;
                    }
                };
                let Some(path_str) = path.to_str().map(str::to_owned) else {
                    let _ = tx.send(PdfResponse::FatalError("Path is not valid UTF-8".into()));
                    return;
                };
                let epoch = st.alloc_epoch();
                st.doc_id_by_path.insert(path_str.clone(), doc_id);
                st.docs_by_id.insert(
                    doc_id,
                    DocEntry {
                        path: path_str.clone(),
                        tx,
                        sizes: Vec::new(),
                        epoch,
                    },
                );
                super::OPEN_PDF_PATHS
                    .lock()
                    .unwrap()
                    .insert(doc_id, path_key);
                let _ = self.worker_tx.send(RenderJob {
                    path: path_str,
                    kind: JobKind::Sizes,
                    epoch,
                });
            }
            PdfRequest::ActivateDocument { doc_id } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let _ = self.worker_tx.send(RenderJob {
                        path: doc.path.clone(),
                        kind: JobKind::ActivateDocument,
                        epoch: doc.epoch,
                    });
                }
            }
            PdfRequest::RenderPage {
                doc_id,
                page,
                scale: _,
                generation,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let (path, epoch) = (doc.path.clone(), doc.epoch);
                    st.page_gen.insert((doc_id, page), generation);
                    let _ = self.worker_tx.send(RenderJob {
                        path,
                        kind: JobKind::Page(page as usize),
                        epoch,
                    });
                }
            }
            PdfRequest::RenderThumbnail {
                doc_id,
                page,
                max_size: _,
                generation,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let (path, epoch) = (doc.path.clone(), doc.epoch);
                    st.thumb_gen.insert((doc_id, page), generation);
                    let _ = self.worker_tx.send(RenderJob {
                        path,
                        kind: JobKind::Thumb(page as usize),
                        epoch,
                    });
                }
            }
            PdfRequest::ExtractText {
                doc_id,
                page,
                display_w,
                display_h,
                generation,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let (path, epoch) = (doc.path.clone(), doc.epoch);
                    st.text_meta
                        .insert((doc_id, page), (display_w, display_h, generation));
                    let _ = self.worker_tx.send(RenderJob {
                        path,
                        kind: JobKind::Text(page as usize),
                        epoch,
                    });
                }
            }
            PdfRequest::ExtractLinks {
                doc_id,
                page,
                display_w,
                display_h,
                generation,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let (path, epoch) = (doc.path.clone(), doc.epoch);
                    st.link_meta
                        .insert((doc_id, page), (display_w, display_h, generation));
                    let _ = self.worker_tx.send(RenderJob {
                        path,
                        kind: JobKind::Links(page as usize),
                        epoch,
                    });
                }
            }
            PdfRequest::RenderPin {
                doc_id,
                page,
                pin_id,
                bbox,
                zoom: _,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let (w, h) = doc
                        .sizes
                        .get(page as usize)
                        .copied()
                        .unwrap_or((612.0, 792.0));
                    if w <= 0.0 || h <= 0.0 {
                        return;
                    }
                    let (x0, y0, x1, y1) = bbox;
                    let norm_bbox = [
                        (x0 / w).clamp(0.0, 1.0),
                        (y0 / h).clamp(0.0, 1.0),
                        ((x1 - x0) / w).clamp(0.001, 1.0),
                        ((y1 - y0) / h).clamp(0.001, 1.0),
                    ];
                    let _ = self.worker_tx.send(RenderJob {
                        path: doc.path.clone(),
                        kind: JobKind::PinSvg {
                            page: page as usize,
                            pin_id,
                            bbox: norm_bbox,
                        },
                        epoch: doc.epoch,
                    });
                }
            }
            PdfRequest::PrunePages {
                doc_id,
                first,
                last,
                keep_start,
                keep_end,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let _ = self.worker_tx.send(RenderJob {
                        path: doc.path.clone(),
                        kind: JobKind::PrunePages {
                            first,
                            last,
                            keep_start,
                            keep_end,
                        },
                        epoch: doc.epoch,
                    });
                }
            }
            PdfRequest::PruneThumbs {
                doc_id,
                first,
                last,
                keep_start,
                keep_end,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let _ = self.worker_tx.send(RenderJob {
                        path: doc.path.clone(),
                        kind: JobKind::PruneThumbs {
                            first,
                            last,
                            keep_start,
                            keep_end,
                        },
                        epoch: doc.epoch,
                    });
                }
            }
            PdfRequest::DeletePages { doc_id, pages } => {
                if st.docs_by_id.contains_key(&doc_id) {
                    let new_epoch = st.alloc_epoch();
                    if let Some(doc_mut) = st.docs_by_id.get_mut(&doc_id) {
                        doc_mut.epoch = new_epoch;
                    }
                    let path = st.docs_by_id[&doc_id].path.clone();
                    let _ = self.worker_tx.send(RenderJob {
                        path,
                        kind: JobKind::DeletePages(pages),
                        epoch: new_epoch,
                    });
                }
            }
            PdfRequest::ExtractPages {
                doc_id,
                pages,
                dest_path,
            } => {
                if let Some(doc) = st.docs_by_id.get(&doc_id) {
                    let _ = self.worker_tx.send(RenderJob {
                        path: doc.path.clone(),
                        kind: JobKind::ExtractPages(pages, dest_path),
                        epoch: doc.epoch,
                    });
                }
            }
            PdfRequest::CloseDocument { doc_id } => {
                if let Some(doc) = st.docs_by_id.remove(&doc_id) {
                    if st.doc_id_by_path.get(&doc.path) == Some(&doc_id) {
                        st.doc_id_by_path.remove(&doc.path);
                    }
                    st.text_meta.retain(|(id, _), _| *id != doc_id);
                    st.link_meta.retain(|(id, _), _| *id != doc_id);
                    st.page_gen.retain(|(id, _), _| *id != doc_id);
                    st.thumb_gen.retain(|(id, _), _| *id != doc_id);
                    super::OPEN_PDF_PATHS.lock().unwrap().remove(&doc_id);
                    let _ = self.worker_tx.send(RenderJob {
                        path: doc.path,
                        kind: JobKind::Close,
                        epoch: doc.epoch,
                    });
                    info!("PDF Bridge: 文档 {doc_id} 已关闭");
                }
            }
            PdfRequest::Shutdown => {
                st.docs_by_id.clear();
                st.doc_id_by_path.clear();
                super::OPEN_PDF_PATHS.lock().unwrap().clear();
            }
        }
    }
}

fn dispatch_result(
    state: &Arc<Mutex<BridgeState>>,
    worker_tx: &Sender<RenderJob>,
    (job, outcome): RenderResult,
) {
    let mut st = state.lock().unwrap();
    let Some(&doc_id) = st.doc_id_by_path.get(&job.path) else {
        return;
    };
    let Some(doc) = st.docs_by_id.get(&doc_id) else {
        return;
    };
    if job.epoch != doc.epoch
        && !matches!(
            job.kind,
            JobKind::DeletePages(_) | JobKind::ExtractPages(_, _)
        )
    {
        return;
    }
    let tx = doc.tx.clone();
    match outcome {
        Ok(RenderOutput::Document { path, sizes }) => {
            let page_count = sizes.len();
            if let Some(doc_mut) = st.docs_by_id.get_mut(&doc_id) {
                doc_mut.sizes = sizes.clone();
            }
            let epoch = st.docs_by_id[&doc_id].epoch;
            let _ = tx.send(PdfResponse::DocumentLoaded {
                doc_id,
                page_count,
                page_sizes: sizes,
            });
            let _ = worker_tx.send(RenderJob {
                path,
                kind: JobKind::Navigation,
                epoch,
            });
        }
        Ok(RenderOutput::Navigation { nav, .. }) => {
            let outlines = build_outline_tree(&nav.outline);
            let _ = tx.send(PdfResponse::OutlineExtracted { doc_id, outlines });
        }
        Ok(RenderOutput::Page { page, rendered, .. }) => {
            let page_u16 = page as u16;
            if matches!(job.kind, JobKind::Thumb(_)) {
                let generation = st.thumb_gen.remove(&(doc_id, page_u16)).unwrap_or(0);
                let _ = tx.send(PdfResponse::ThumbnailRendered {
                    page: page_u16,
                    generation,
                    svg: rendered.svg,
                    width_pt: rendered.width,
                    height_pt: rendered.height,
                });
            } else {
                let generation = st.page_gen.remove(&(doc_id, page_u16)).unwrap_or(0);
                let _ = tx.send(PdfResponse::PageRendered {
                    page: page_u16,
                    generation,
                    svg: rendered.svg,
                    width_pt: rendered.width,
                    height_pt: rendered.height,
                });
            }
        }
        Ok(RenderOutput::Text { page, text, .. }) => {
            let page_u16 = page as u16;
            let (display_w, display_h, generation) = st
                .text_meta
                .remove(&(doc_id, page_u16))
                .unwrap_or((text.page_size.0, text.page_size.1, 0));
            let data = convert_page_text(&text, display_w, display_h);
            let _ = tx.send(PdfResponse::TextExtracted {
                page: page_u16,
                generation,
                data,
            });
        }
        Ok(RenderOutput::Links { page, links, .. }) => {
            let page_u16 = page as u16;
            let (display_w, display_h, generation) = st
                .link_meta
                .remove(&(doc_id, page_u16))
                .unwrap_or((1.0, 1.0, 0));
            let converted = links
                .into_iter()
                .map(|link| {
                    let [vx, vy, vw, vh] = link.view_rect;
                    let target = match link.target {
                        pdf_service::navigation::LinkTarget::Page { page, fraction } => {
                            LinkTarget::Internal {
                                page: page as u16,
                                normalized_y: Some(fraction),
                            }
                        }
                        pdf_service::navigation::LinkTarget::Uri(url) => {
                            LinkTarget::External { url }
                        }
                    };
                    LinkInfo {
                        left: vx * display_w,
                        top: vy * display_h,
                        right: (vx + vw) * display_w,
                        bottom: (vy + vh) * display_h,
                        target,
                    }
                })
                .collect();
            let _ = tx.send(PdfResponse::LinksExtracted {
                page: page_u16,
                generation,
                data: LinkPageData {
                    display_w,
                    display_h,
                    links: converted,
                },
            });
        }
        Ok(RenderOutput::PinSvg {
            pin_id,
            svg,
            natural_width,
            natural_height,
            ..
        }) => {
            let _ = tx.send(PdfResponse::PinRendered {
                pin_id,
                svg,
                width_pt: natural_width,
                height_pt: natural_height,
            });
        }
        Ok(RenderOutput::PagesDeleted { pages, .. }) => {
            if let Some(doc_mut) = st.docs_by_id.get_mut(&doc_id) {
                for &p in &pages {
                    let idx = p as usize;
                    if idx < doc_mut.sizes.len() {
                        doc_mut.sizes.remove(idx);
                    }
                }
                let page_count = doc_mut.sizes.len();
                let page_sizes = doc_mut.sizes.clone();
                let _ = tx.send(PdfResponse::DocumentModified {
                    doc_id,
                    page_count,
                    page_sizes,
                    deleted_pages: pages,
                });
            }
        }
        Ok(RenderOutput::PagesExtracted { .. }) => {}
        Err(message) => {
            error!("pdf_service job failed {:?}: {message}", job.kind);
            if matches!(job.kind, JobKind::Sizes | JobKind::DeletePages(_)) {
                let _ = tx.send(PdfResponse::FatalError(message));
            }
        }
    }
}

fn convert_page_text(
    page_text: &pdf_service::text::PageText,
    display_w: f32,
    display_h: f32,
) -> TextPageData {
    let scale = if page_text.page_size.0 > 0.0 {
        display_w / page_text.page_size.0
    } else {
        1.0
    };
    let mut chars = Vec::new();
    let mut next_id = 0usize;
    for line in &page_text.lines {
        for ch in &line.chars {
            if let Some([nx, ny, nw, nh]) =
                page_text.display_fraction(ch.x, ch.y, ch.width, ch.height)
            {
                let x = nx * display_w;
                let y = ny * display_h;
                let baseline = page_text
                    .display_fraction(ch.x, ch.baseline, ch.width, 0.0)
                    .map(|[_, by, _, _]| by * display_h)
                    .unwrap_or(y + nh * display_h);
                chars.push(TextChar {
                    id: next_id,
                    char: ch.ch,
                    x,
                    y,
                    width: nw * display_w,
                    height: nh * display_h,
                    font_size: ch.size * scale,
                    baseline,
                });
                next_id += 1;
            }
        }
    }
    TextPageData { chars, display_w }
}

fn build_outline_tree(entries: &[pdf_service::navigation::OutlineEntry]) -> Vec<OutlineItem> {
    let mut roots: Vec<OutlineItem> = Vec::new();
    let mut stack: Vec<(usize, OutlineItem)> = Vec::new();
    for entry in entries {
        let page_index = match entry.target {
            Some(pdf_service::navigation::LinkTarget::Page { page, .. }) => page as u16,
            _ => 0,
        };
        let item = OutlineItem {
            title: entry.title.clone(),
            page_index,
            children: Vec::new(),
        };
        while let Some((top_level, _)) = stack.last() {
            if *top_level >= entry.level {
                let (_, finished) = stack.pop().unwrap();
                if let Some((_, parent)) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    roots.push(finished);
                }
            } else {
                break;
            }
        }
        stack.push((entry.level, item));
    }
    while let Some((_, finished)) = stack.pop() {
        if let Some((_, parent)) = stack.last_mut() {
            parent.children.push(finished);
        } else {
            roots.push(finished);
        }
    }
    roots
}
