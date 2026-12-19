use gpui::{AppContext, Context, Entity, ScrollHandle};
use log::{error, info, warn};
use models::Literature;
use models::local_state::{PdfTabEntry, PdfTabSession};
use services::app::MainApp;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::pdf::{PdfReaderEvent, PdfReaderView};
use crate::ui::views::main_window::{AppPdfDelegate, MainWindow};

/// 最多同时驻留内存的已加载 PDF 标签页数（含当前激活标签），对齐 NSH `MAX_OPEN_DOCUMENTS`。
pub(crate) const MAX_OPEN_DOCUMENTS: usize = 6;
/// 重启后最多恢复的标签页数，对齐 NSH。
pub(crate) const MAX_PERSISTED_TABS: usize = 20;
const SESSION_SAVE_DEBOUNCE: Duration = Duration::from_millis(300);

pub(crate) struct PdfTabInfo {
    pub(crate) literature: Arc<Literature>,
    pub(crate) attachment_id: String,
    pub(crate) path: PathBuf,
}

struct SessionWriterState {
    latest_seq: u64,
    last_saved: Option<PdfTabSession>,
}

/// 串行化后台防抖写入与退出同步刷新，保证旧快照不会覆盖新快照，
/// 且仅在 SQLite 写入成功后才推进 `last_saved`。
struct SessionWriter {
    write_lock: Mutex<()>,
    state: Mutex<SessionWriterState>,
}

impl SessionWriter {
    fn new() -> Self {
        Self {
            write_lock: Mutex::new(()),
            state: Mutex::new(SessionWriterState {
                latest_seq: 0,
                last_saved: None,
            }),
        }
    }

    fn set_last_saved(&self, session: PdfTabSession) {
        if let Ok(mut state) = self.state.lock() {
            state.last_saved = Some(session);
        }
    }

    fn next_seq(&self) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.latest_seq = state.latest_seq.wrapping_add(1);
        state.latest_seq
    }

    fn is_current(&self, seq: u64) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .latest_seq
            == seq
    }

    fn write_if_current<F>(&self, seq: u64, snapshot: PdfTabSession, write_fn: F) -> bool
    where
        F: FnOnce(&PdfTabSession) -> anyhow::Result<()>,
    {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.latest_seq != seq || state.last_saved.as_ref() == Some(&snapshot) {
                return false;
            }
        }
        match write_fn(&snapshot) {
            Ok(()) => {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                state.last_saved = Some(snapshot);
                true
            }
            Err(err) => {
                warn!("PdfWindowController: 保存标签页会话失败: {err}");
                false
            }
        }
    }
}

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

/// 生成有序且有上限的会话快照。超过 `max_tabs` 时优先保留当前激活标签。
fn build_session_snapshot(
    order: &[String],
    lookup: impl Fn(&str) -> Option<PdfTabEntry>,
    active_tab_id: Option<&str>,
    max_tabs: usize,
) -> PdfTabSession {
    let valid_ids: Vec<&String> = order
        .iter()
        .filter(|id| lookup(id.as_str()).is_some_and(|meta| !meta.attachment_id.is_empty()))
        .collect();

    let kept_ids: HashSet<&str> = if valid_ids.len() <= max_tabs {
        valid_ids.iter().map(|id| id.as_str()).collect()
    } else {
        let active_valid = active_tab_id.filter(|id| valid_ids.iter().any(|v| v.as_str() == *id));
        let mut kept: HashSet<&str> = HashSet::with_capacity(max_tabs);
        if let Some(active) = active_valid {
            kept.insert(active);
        }
        for id in &valid_ids {
            if kept.len() >= max_tabs {
                break;
            }
            kept.insert(id.as_str());
        }
        kept
    };

    let tabs: Vec<PdfTabEntry> = valid_ids
        .into_iter()
        .filter(|id| kept_ids.contains(id.as_str()))
        .filter_map(|id| lookup(id.as_str()))
        .collect();

    let persisted_active = active_tab_id
        .filter(|id| kept_ids.contains(*id))
        .map(str::to_owned);

    PdfTabSession {
        tabs,
        active_tab_id: persisted_active,
    }
}

pub struct PdfWindowController {
    app: Arc<MainApp>,
    pub(crate) active_tab_id: Option<String>,
    focus_generation: Arc<AtomicU64>,
    open_pdf_tabs: HashMap<String, Option<Entity<PdfReaderView>>>,
    tab_last_used: HashMap<String, Instant>,
    pub(crate) open_pdf_tab_order: Vec<String>,
    pub(crate) pdf_tab_info: HashMap<String, PdfTabInfo>,
    tab_preparing: HashSet<String>,
    tab_load_errors: HashMap<String, String>,
    pub(crate) tab_scroll_handle: ScrollHandle,
    session_writer: Arc<SessionWriter>,
    session_loaded: bool,
    restoring: bool,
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
            pdf_tab_info: HashMap::new(),
            tab_preparing: HashSet::new(),
            tab_load_errors: HashMap::new(),
            tab_scroll_handle: ScrollHandle::new(),
            session_writer: Arc::new(SessionWriter::new()),
            session_loaded: true,
            restoring: false,
        }
    }

    pub fn set_session_loaded(&mut self, loaded: bool) {
        self.session_loaded = loaded;
    }

    pub fn tab_load_error(&self, doc_id: &str) -> Option<&str> {
        self.tab_load_errors.get(doc_id).map(String::as_str)
    }

    pub fn is_tab_preparing(&self, doc_id: &str) -> bool {
        self.tab_preparing.contains(doc_id)
    }

    pub fn retry_tab_load(&mut self, doc_id: String, cx: &mut Context<MainWindow>) {
        self.tab_load_errors.remove(&doc_id);
        self.activate_pdf_tab(doc_id, cx);
    }

    pub fn open_pdf(
        &mut self,
        lit: Arc<Literature>,
        attachment_id: Option<&str>,
        path: PathBuf,
        cx: &mut Context<MainWindow>,
    ) {
        let resolved_att_id = attachment_id.map(str::to_owned).or_else(|| {
            let path_str = path.to_string_lossy();
            lit.attachments
                .iter()
                .find(|a| a.file_path == path_str)
                .map(|a| a.id.clone())
        });
        let doc_id = resolved_att_id
            .as_deref()
            .map(|att_id| format!("{}::{att_id}", lit.id))
            .unwrap_or_else(|| lit.id.clone());

        if self.open_pdf_tabs.contains_key(&doc_id) {
            info!("PdfWindowController: PDF 已打开，切换标签: {doc_id}");
            if let Some(info) = self.pdf_tab_info.get_mut(&doc_id) {
                info.literature = lit;
                info.path = path;
            }
            self.tab_load_errors.remove(&doc_id);
            self.activate_pdf_tab(doc_id, cx);
            return;
        }

        info!("PdfWindowController: 打开 PDF 标签: {doc_id}");
        self.pdf_tab_info.insert(
            doc_id.clone(),
            PdfTabInfo {
                literature: lit,
                attachment_id: resolved_att_id.unwrap_or_default(),
                path,
            },
        );
        self.open_pdf_tabs.insert(doc_id.clone(), None);
        self.open_pdf_tab_order.push(doc_id.clone());

        self.activate_pdf_tab(doc_id, cx);
    }

    pub fn activate_library(&mut self, cx: &mut Context<MainWindow>) {
        self.focus_generation.fetch_add(1, Ordering::Relaxed);
        let changed = self.active_tab_id.is_some();
        self.active_tab_id = None;
        if changed {
            self.persist_session(cx);
        }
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
            self.reload_pdf_tab(doc_id.clone(), cx);
        }
        if changed {
            let seq = self.focus_generation.fetch_add(1, Ordering::Relaxed) + 1;
            let guard = Some((seq, self.focus_generation.clone()));
            if let Some(view) = self.active_pdf_view() {
                view.update(cx, |view, _| {
                    view.request_reader_focus(guard);
                });
            }
            self.persist_session(cx);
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

    fn prepare_missing_attachment(
        &mut self,
        doc_id: String,
        attachment_id: String,
        cx: &mut Context<MainWindow>,
    ) {
        if !self.tab_preparing.insert(doc_id.clone()) {
            return;
        }
        self.tab_load_errors.remove(&doc_id);
        let app = self.app.clone();
        cx.spawn(
            move |this: gpui::WeakEntity<MainWindow>, cx: &mut gpui::AsyncApp| {
                let mut cx = cx.clone();
                async move {
                    let result = app.prepare_attachment_for_open(&attachment_id).await;
                    let _ = this.update(&mut cx, |mw, cx| {
                        mw.pdf_tabs.tab_preparing.remove(&doc_id);
                        match result {
                            Ok(prepared) => {
                                if let Some(meta) = mw.pdf_tabs.pdf_tab_info.get_mut(&doc_id) {
                                    meta.path = prepared.local_path;
                                } else {
                                    return;
                                }
                                mw.pdf_tabs.tab_load_errors.remove(&doc_id);
                                // 仅在用户仍停留在该标签时才创建阅读器并聚焦，避免覆盖后续切换
                                if mw.pdf_tabs.active_tab_id.as_deref() == Some(doc_id.as_str()) {
                                    mw.pdf_tabs.reload_pdf_tab(doc_id.clone(), cx);
                                    let seq = mw
                                        .pdf_tabs
                                        .focus_generation
                                        .fetch_add(1, Ordering::Relaxed)
                                        + 1;
                                    let guard = Some((seq, mw.pdf_tabs.focus_generation.clone()));
                                    if let Some(view) = mw.pdf_tabs.active_pdf_view() {
                                        view.update(cx, |view, _| view.request_reader_focus(guard));
                                    }
                                    mw.pdf_tabs.evict_excess_tabs();
                                }
                            }
                            Err(err) => {
                                warn!("PdfWindowController: 准备附件失败 ({doc_id}): {err}");
                                mw.pdf_tabs.tab_load_errors.insert(doc_id, err.to_string());
                            }
                        }
                        cx.notify();
                    });
                }
            },
        )
        .detach();
    }

    fn reload_pdf_tab(&mut self, doc_id: String, cx: &mut Context<MainWindow>) {
        let Some(meta) = self.pdf_tab_info.get(&doc_id) else {
            return;
        };
        let lit = meta.literature.clone();
        let attachment_id = meta.attachment_id.clone();
        let path = meta.path.clone();

        if !path.exists() {
            if !attachment_id.is_empty() {
                info!(
                    "PdfWindowController: PDF 文件不在本地，异步准备附件: {doc_id} ({})",
                    path.display()
                );
                self.prepare_missing_attachment(doc_id, attachment_id, cx);
            } else {
                self.tab_load_errors
                    .insert(doc_id, format!("File not found: {}", path.display()));
            }
            return;
        }

        let app = self.app.clone();
        let doc_id_for_open = doc_id.clone();
        let lit_id = lit.id.clone();

        let (pdf_service, response_rx) = match services::pdf::PdfService::new(path.clone()) {
            Ok(pair) => pair,
            Err(err) => {
                error!("PdfWindowController: 创建 PdfService 失败 ({doc_id}): {err:#}");
                self.tab_load_errors.insert(doc_id, err.to_string());
                return;
            }
        };
        self.tab_load_errors.remove(&doc_id);
        let delegate = Arc::new(AppPdfDelegate {
            app,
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

    pub fn close_attachment_for_update(
        &mut self,
        attachment_id: &str,
        cx: &mut Context<MainWindow>,
    ) -> Option<(Arc<Literature>, PathBuf)> {
        let suffix = format!("::{attachment_id}");
        let id = self
            .pdf_tab_info
            .keys()
            .find(|id| id.ends_with(&suffix))?
            .clone();
        let meta = self.pdf_tab_info.get(&id)?;
        let literature = meta.literature.clone();
        let path = meta.path.clone();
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
        self.pdf_tab_info.remove(doc_id);
        self.tab_preparing.remove(doc_id);
        self.tab_load_errors.remove(doc_id);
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

        self.persist_session(cx);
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

    pub fn snapshot_session(&self) -> PdfTabSession {
        build_session_snapshot(
            &self.open_pdf_tab_order,
            |id| {
                let meta = self.pdf_tab_info.get(id)?;
                Some(PdfTabEntry {
                    literature_id: meta.literature.id.clone(),
                    attachment_id: meta.attachment_id.clone(),
                })
            },
            self.active_tab_id.as_deref(),
            MAX_PERSISTED_TABS,
        )
    }

    pub fn persist_session(&mut self, cx: &mut Context<MainWindow>) {
        if !self.session_loaded || self.restoring {
            return;
        }
        let writer = self.session_writer.clone();
        let seq = writer.next_seq();
        let lsm = self.app.local_state_manager.clone();
        cx.spawn(
            move |this: gpui::WeakEntity<MainWindow>, cx: &mut gpui::AsyncApp| {
                let mut cx = cx.clone();
                async move {
                    cx.background_executor().timer(SESSION_SAVE_DEBOUNCE).await;
                    if !writer.is_current(seq) {
                        return;
                    }
                    let snapshot = this
                        .update(&mut cx, |mw, _| {
                            if !mw.pdf_tabs.session_loaded || mw.pdf_tabs.restoring {
                                return None;
                            }
                            Some(mw.pdf_tabs.snapshot_session())
                        })
                        .ok()
                        .flatten();
                    if let Some(snap) = snapshot {
                        cx.background_executor()
                            .spawn(async move {
                                writer.write_if_current(seq, snap, |s| lsm.save_pdf_tab_session(s));
                            })
                            .await;
                    }
                }
            },
        )
        .detach();
    }

    /// 退出前同步落盘最新会话快照：使旧任务失效、等待正在进行的写入结束后再写最新快照。
    pub fn flush_session(&mut self) {
        if !self.session_loaded || self.restoring {
            return;
        }
        let seq = self.session_writer.next_seq();
        let snap = self.snapshot_session();
        let lsm = self.app.local_state_manager.clone();
        self.session_writer
            .write_if_current(seq, snap, |s| lsm.save_pdf_tab_session(s));
    }

    /// 启动时批量恢复未加载标签页，仅激活上次停留的那一个（若有）。
    pub fn restore_session(
        &mut self,
        session: PdfTabSession,
        literatures: &[Arc<Literature>],
        cx: &mut Context<MainWindow>,
    ) {
        let lit_map: HashMap<&str, &Arc<Literature>> =
            literatures.iter().map(|l| (l.id.as_str(), l)).collect();

        self.restoring = true;
        let mut seen = HashSet::new();
        for entry in session.tabs.into_iter().take(MAX_PERSISTED_TABS) {
            let doc_id = format!("{}::{}", entry.literature_id, entry.attachment_id);
            if !seen.insert(doc_id.clone()) {
                continue;
            }
            let Some(lit) = lit_map.get(entry.literature_id.as_str()) else {
                continue;
            };
            let Some(att) = lit.attachments.iter().find(|a| a.id == entry.attachment_id) else {
                continue;
            };
            self.open_pdf_tabs.insert(doc_id.clone(), None);
            self.open_pdf_tab_order.push(doc_id.clone());
            self.pdf_tab_info.insert(
                doc_id,
                PdfTabInfo {
                    literature: (*lit).clone(),
                    attachment_id: att.id.clone(),
                    path: PathBuf::from(&att.file_path),
                },
            );
        }

        let target_active = session
            .active_tab_id
            .filter(|id| self.open_pdf_tabs.contains_key(id));
        if let Some(active_id) = target_active {
            self.activate_pdf_tab(active_id, cx);
        } else {
            self.active_tab_id = None;
        }
        self.session_writer.set_last_saved(self.snapshot_session());
        self.restoring = false;
    }
}

impl Drop for PdfWindowController {
    fn drop(&mut self) {
        self.flush_session();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn build_session_snapshot_preserves_active_tab_over_cap() {
        let mut order = Vec::new();
        let mut info = HashMap::new();
        for i in 1..=25 {
            let lit_id = format!("lit-{i:02}");
            let att_id = format!("att-{i:02}");
            let doc_id = format!("{lit_id}::{att_id}");
            info.insert(
                doc_id.clone(),
                PdfTabEntry {
                    literature_id: lit_id,
                    attachment_id: att_id,
                },
            );
            order.push(doc_id);
        }

        let snap = build_session_snapshot(
            &order,
            |id| info.get(id).cloned(),
            Some("lit-23::att-23"),
            20,
        );
        assert_eq!(snap.tabs.len(), 20);
        assert_eq!(snap.active_tab_id.as_deref(), Some("lit-23::att-23"));
        assert_eq!(snap.tabs[0].literature_id, "lit-01");
        assert_eq!(snap.tabs[18].literature_id, "lit-19");
        assert_eq!(snap.tabs[19].literature_id, "lit-23");
    }

    #[test]
    fn build_session_snapshot_keeps_library_active_state() {
        let mut info = HashMap::new();
        info.insert(
            "lit-1::att-1".to_owned(),
            PdfTabEntry {
                literature_id: "lit-1".to_owned(),
                attachment_id: "att-1".to_owned(),
            },
        );
        let snap = build_session_snapshot(
            &["lit-1::att-1".to_owned()],
            |id| info.get(id).cloned(),
            None,
            20,
        );
        assert_eq!(snap.tabs.len(), 1);
        assert_eq!(snap.active_tab_id, None);
    }

    #[test]
    fn session_writer_ignores_stale_seq_and_failed_writes() {
        let writer = SessionWriter::new();
        let s1 = PdfTabSession {
            tabs: vec![PdfTabEntry {
                literature_id: "lit-1".to_owned(),
                attachment_id: "att-1".to_owned(),
            }],
            active_tab_id: Some("lit-1::att-1".to_owned()),
        };
        let s2 = PdfTabSession {
            tabs: vec![],
            active_tab_id: None,
        };

        let seq1 = writer.next_seq();
        // 写入失败不得推进 last_saved
        assert!(!writer.write_if_current(seq1, s1.clone(), |_| anyhow::bail!("disk full")));
        assert!(writer.state.lock().unwrap().last_saved.is_none());

        // 新快照 seq2 使旧快照 seq1 失效
        let seq2 = writer.next_seq();
        assert!(!writer.write_if_current(seq1, s1.clone(), |_| panic!("stale write must not run")));
        assert!(writer.write_if_current(seq2, s2.clone(), |_| Ok(())));
        assert_eq!(writer.state.lock().unwrap().last_saved.as_ref(), Some(&s2));
        // 相同内容不再重复写入
        assert!(
            !writer.write_if_current(seq2, s2.clone(), |_| panic!("duplicate write must not run"))
        );

        // 写入 s1 期间若 latest_seq 被递增（用户切回 s2），last_saved 仍须反映已落盘的 s1，
        // 避免后续切回 s2 时误判为“已保存”而跳过写入。
        let seq3 = writer.next_seq();
        let mut seq4 = 0;
        assert!(writer.write_if_current(seq3, s1.clone(), |_| {
            seq4 = writer.next_seq();
            Ok(())
        }));
        assert_eq!(writer.state.lock().unwrap().last_saved.as_ref(), Some(&s1));
        assert!(writer.write_if_current(seq4, s2.clone(), |_| Ok(())));
        assert_eq!(writer.state.lock().unwrap().last_saved.as_ref(), Some(&s2));
    }
}
