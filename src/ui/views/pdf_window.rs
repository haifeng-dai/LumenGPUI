use gpui::{AppContext, Context, Entity, ScrollHandle};
use log::info;
use models::Literature;
use services::app::MainApp;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::pdf::{PdfReaderEvent, PdfReaderView};
use crate::ui::views::main_window::{AppPdfDelegate, MainWindow};

/// 最多同时驻留内存的已加载 PDF 标签页数（含当前激活标签），对齐 NSH `MAX_OPEN_DOCUMENTS`。
pub(crate) const MAX_OPEN_DOCUMENTS: usize = 6;

/// 计算需要从内存卸载的后台标签页 ID（最久未访问优先；当前激活标签永不卸载）。
fn tabs_to_evict(
    loaded: &[(String, Instant)],
    active_id: Option<&str>,
    max_open: usize,
) -> Vec<String> {
    let mut others: Vec<&(String, Instant)> = loaded
        .iter()
        .filter(|(id, _)| Some(id.as_str()) != active_id)
        .collect();
    others.sort_by_key(|(_, used)| *used);
    let keep_others = max_open.saturating_sub(usize::from(active_id.is_some()));
    let overflow = others.len().saturating_sub(keep_others);
    others
        .into_iter()
        .take(overflow)
        .map(|(id, _)| id.clone())
        .collect()
}

pub struct PdfWindowController {
    app: Arc<MainApp>,
    pub(crate) active_tab_id: Option<String>,
    focus_generation: Arc<AtomicU64>,
    open_pdf_tabs: HashMap<String, Option<Entity<PdfReaderView>>>,
    tab_last_used: HashMap<String, Instant>,
    pub(crate) open_pdf_tab_order: Vec<String>,
    pub(crate) pdf_tab_titles: HashMap<String, String>,
    pdf_tab_paths: HashMap<String, (Arc<Literature>, Option<PathBuf>)>,
    pub(crate) tab_scroll_handle: ScrollHandle,
}

impl PdfWindowController {
    pub fn new(app: Arc<MainApp>) -> Self {
        Self {
            app,
            active_tab_id: None,
            focus_generation: Arc::new(AtomicU64::new(0)),
            open_pdf_tabs: HashMap::new(),
            tab_last_used: HashMap::new(),
            open_pdf_tab_order: Vec::new(),
            pdf_tab_titles: HashMap::new(),
            pdf_tab_paths: HashMap::new(),
            tab_scroll_handle: ScrollHandle::new(),
        }
    }

    pub fn open_pdf(
        &mut self,
        lit: Arc<Literature>,
        attachment_id: Option<&str>,
        path: PathBuf,
        cx: &mut Context<MainWindow>,
    ) {
        let doc_id = attachment_id
            .map(|att_id| format!("{}::{}", lit.id, att_id))
            .unwrap_or_else(|| lit.id.clone());

        if self.open_pdf_tabs.contains_key(&doc_id) {
            info!("PdfWindowController: PDF 已打开，切换标签: {doc_id}");
            self.activate_pdf_tab(doc_id, cx);
            return;
        }

        info!("PdfWindowController: 打开 PDF 标签: {doc_id}");

        self.pdf_tab_titles
            .insert(doc_id.clone(), lit.title.clone());
        self.pdf_tab_paths
            .insert(doc_id.clone(), (lit.clone(), Some(path)));

        self.open_pdf_tabs.insert(doc_id.clone(), None);
        self.open_pdf_tab_order.push(doc_id.clone());

        self.activate_pdf_tab(doc_id, cx);
    }

    pub fn activate_library(&mut self, cx: &mut Context<MainWindow>) {
        self.focus_generation.fetch_add(1, Ordering::Relaxed);
        self.active_tab_id = None;
        cx.notify();
    }

    pub fn activate_pdf_tab(&mut self, doc_id: String, cx: &mut Context<MainWindow>) {
        let changed = self.active_tab_id.as_deref() != Some(doc_id.as_str());
        self.active_tab_id = Some(doc_id.clone());
        self.tab_last_used.insert(doc_id.clone(), Instant::now());

        if let Some(tab_index) = self.open_pdf_tab_order.iter().position(|id| id == &doc_id) {
            self.tab_scroll_handle.scroll_to_item(tab_index);
        }

        if self.open_pdf_tabs.get(&doc_id).is_none_or(|v| v.is_none()) {
            self.reload_pdf_tab(doc_id, cx);
        }
        if changed {
            let seq = self.focus_generation.fetch_add(1, Ordering::Relaxed) + 1;
            let guard = Some((seq, self.focus_generation.clone()));
            if let Some(view) = self.active_pdf_view() {
                view.update(cx, |view, _| {
                    view.request_reader_focus(guard);
                });
            }
        }
        self.evict_excess_tabs();
        cx.notify();
    }

    fn evict_excess_tabs(&mut self) {
        let now = Instant::now();
        let loaded: Vec<(String, Instant)> = self
            .open_pdf_tabs
            .iter()
            .filter_map(|(id, view)| {
                view.as_ref().map(|_| {
                    (
                        id.clone(),
                        self.tab_last_used.get(id).copied().unwrap_or(now),
                    )
                })
            })
            .collect();
        let evicted = tabs_to_evict(&loaded, self.active_tab_id.as_deref(), MAX_OPEN_DOCUMENTS);
        for id in evicted {
            if let Some(slot) = self.open_pdf_tabs.get_mut(&id) {
                *slot = None;
                info!(
                    "PdfWindowController: 超过上限 ({MAX_OPEN_DOCUMENTS})，卸载后台标签页缓存: {id}"
                );
            }
        }
    }

    fn reload_pdf_tab(&mut self, doc_id: String, cx: &mut Context<MainWindow>) {
        if let Some((lit, preferred_path)) = self.pdf_tab_paths.get(&doc_id).cloned() {
            let path = preferred_path.clone().or_else(|| {
                lit.attachments
                    .iter()
                    .find(|a| a.is_main)
                    .map(|a| PathBuf::from(&a.file_path))
            });
            let Some(path) = path else {
                return;
            };

            let app = self.app.clone();
            let doc_id_for_open = doc_id.clone();
            let lit_id = lit.id.clone();

            let (pdf_service, response_rx) =
                services::pdf::PdfService::new(path.clone()).expect("Failed to create PdfService");
            let delegate = Arc::new(AppPdfDelegate {
                app: app.clone(),
                literature_id: lit_id,
                pdf: services::library::PdfPersistence::new(),
            });

            let view = cx.new(|cx| {
                let mut view = PdfReaderView::new(
                    pdf_service,
                    Some(delegate),
                    doc_id_for_open,
                    path.clone(),
                    cx,
                );
                view.set_document_title(lit.title.clone());
                view.init_workers(response_rx, cx);
                view
            });

            let doc_id_for_close = doc_id.clone();
            cx.subscribe(
                &view,
                move |this, _, event: &PdfReaderEvent, cx| match event {
                    PdfReaderEvent::CloseRequested => {
                        this.pdf_tabs.close_pdf_tab(&doc_id_for_close, cx);
                    }
                },
            )
            .detach();

            self.open_pdf_tabs.insert(doc_id, Some(view));
        }
    }

    pub fn close_attachment_for_update(
        &mut self,
        attachment_id: &str,
        cx: &mut Context<MainWindow>,
    ) -> Option<(Arc<Literature>, PathBuf)> {
        let suffix = format!("::{attachment_id}");
        let id = self
            .pdf_tab_paths
            .keys()
            .find(|id| id.ends_with(&suffix))?
            .clone();
        let (literature, path) = self.pdf_tab_paths.get(&id)?.clone();
        let path = path?;
        self.close_pdf_tab(&id, cx);
        Some((literature, path))
    }

    pub fn close_pdf_tab(&mut self, doc_id: &str, cx: &mut Context<MainWindow>) {
        let Some(index) = self.open_pdf_tab_order.iter().position(|id| id == doc_id) else {
            return;
        };
        let was_active = self.active_tab_id.as_deref() == Some(doc_id);

        self.open_pdf_tabs.remove(doc_id);
        self.tab_last_used.remove(doc_id);
        self.pdf_tab_titles.remove(doc_id);
        self.pdf_tab_paths.remove(doc_id);
        self.open_pdf_tab_order.remove(index);

        if was_active {
            let next_id = self
                .open_pdf_tab_order
                .get(index)
                .or_else(|| self.open_pdf_tab_order.last())
                .cloned();
            match next_id {
                Some(id) => self.activate_pdf_tab(id, cx),
                None => self.activate_library(cx),
            }
            return;
        }

        cx.notify();
    }

    pub fn reload_all_pdf_tabs(&mut self, cx: &mut Context<MainWindow>) {
        for view in self.open_pdf_tabs.values().flatten() {
            view.update(cx, |v, cx| {
                v.reload_notes(cx);
                v.reload_chat_sessions(cx);
            });
        }
    }

    pub fn set_language(&mut self, lang: i18n::Language, cx: &mut Context<MainWindow>) {
        for view in self.open_pdf_tabs.values().flatten() {
            view.update(cx, |v, cx| {
                v.set_language(lang, cx);
            });
        }
    }

    pub fn active_pdf_view(&self) -> Option<Entity<PdfReaderView>> {
        self.active_tab_id
            .as_ref()
            .and_then(|id| self.open_pdf_tabs.get(id).cloned().flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn tabs_to_evict_drops_oldest_background_tabs_over_cap() {
        let now = Instant::now();
        let loaded = vec![
            ("a".to_owned(), now - Duration::from_secs(50)),
            ("b".to_owned(), now - Duration::from_secs(40)),
            ("c".to_owned(), now - Duration::from_secs(30)),
            ("d".to_owned(), now - Duration::from_secs(20)),
            ("e".to_owned(), now - Duration::from_secs(10)),
        ];
        assert_eq!(
            tabs_to_evict(&loaded, Some("e"), 3),
            vec!["a".to_owned(), "b".to_owned()]
        );
    }

    #[test]
    fn tabs_to_evict_never_evicts_active_tab() {
        let now = Instant::now();
        let loaded = vec![
            ("old_active".to_owned(), now - Duration::from_secs(100)),
            ("newer".to_owned(), now - Duration::from_secs(10)),
        ];
        assert_eq!(
            tabs_to_evict(&loaded, Some("old_active"), 1),
            vec!["newer".to_owned()]
        );
        assert!(tabs_to_evict(&loaded, Some("old_active"), 2).is_empty());
    }
}
