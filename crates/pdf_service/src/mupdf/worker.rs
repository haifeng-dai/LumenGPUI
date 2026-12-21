//! Dedicated PDF worker thread bridging the NSH reader with Hayro SVG
//! rendering and synchronous MuPDF document inspection. Document handles stay
//! on this thread; results cross the channel as plain text, geometry, and
//! shared `Arc<String>` SVGs scheduled by viewport priority and prune barriers.

use super::{RenderedPage, service::Document};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use tokio::sync::mpsc::UnboundedSender;

/// Bounded LRU caches on the render thread, shared across main reader pages,
/// sidebar thumbnails, and floating pins. UI slots are released outside the
/// viewport (freeing NSH decoded bitmap leases), while this cache keeps recent
/// Hayro SVGs and MuPDF text layers warm for quick scroll-back.
const MAX_CACHED_PAGES: usize = 24;
const MAX_CACHED_PAGE_BYTES: usize = 256 * 1024 * 1024;
const MAX_CACHED_TEXTS: usize = 256;

/// What a job asks for.
///
/// `Page` draws the reader, `Thumb` the sidebar strip, and the text and link
/// requests provide their independent overlays.
#[derive(Clone, Debug, PartialEq)]
pub enum JobKind {
    Close,
    /// Suspend render jobs and release local/shared render caches for this reader
    /// instance while keeping the reader registered and document metadata alive.
    SuspendRender,
    /// Resume accepting render jobs for this reader instance.
    ResumeRender,
    /// Mark `job.path` as the active foreground PDF tab (empty path clears the
    /// active document, e.g. when returning to the library view).
    ActivateDocument,
    /// Drop stale queued `Page` and `Links` jobs outside `keep_start..=keep_end`
    /// for this document and prioritize visible pages in `first..=last`.
    PrunePages {
        first: usize,
        last: usize,
        keep_start: usize,
        keep_end: usize,
    },
    /// Drop stale queued `Thumb` jobs outside `keep_start..=keep_end` for this
    /// document and prioritize visible thumbnails in `first..=last`.
    PruneThumbs {
        first: usize,
        last: usize,
        keep_start: usize,
        keep_end: usize,
    },
    DeletePages(Vec<u16>),
    ExtractPages(Vec<u16>, std::path::PathBuf),
    /// The document's page sizes, to lay out placeholders.
    Sizes,
    /// One page rendered to an SVG.
    Page(usize),
    /// One cropped region of a page rendered as a standalone SVG for a floating pin.
    PinSvg {
        page: usize,
        pin_id: String,
        bbox: [f32; 4],
    },
    /// Link annotations and the outline tree for the whole document.
    Navigation,
    Links(usize),
    /// Thumbnail strip request that reuses the shared page SVG cache and routes
    /// results to the sidebar strip without disturbing reader page slots.
    ///
    /// It also carries the page's text layer back (`RenderOutput::Page::text`):
    /// the strip draws annotation overlays from it so highlights appear in the
    /// same frame as the SVG.
    Thumb(usize),
    /// One page's text layer (characters with page-space boxes).
    Text(usize),
}

/// One request for one reader instance of one document.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderJob {
    pub doc_id: u32,
    pub path: String,
    pub kind: JobKind,
    pub epoch: u64,
    pub render_generation: u64,
}

/// What a job produced.
#[derive(Clone, Debug, PartialEq)]
pub enum RenderOutput {
    /// Per-page sizes in PDF points — enough to lay out every placeholder
    /// before a single page is drawn.
    Document {
        path: String,
        sizes: Vec<(f32, f32)>,
    },
    Page {
        path: String,
        page: usize,
        rendered: RenderedPage,
        /// The page's text layer, returned with a thumbnail raster so the strip
        /// can draw its annotation overlays in the same frame as the image.
        text: Option<super::text::PageText>,
    },
    Text {
        path: String,
        page: usize,
        text: super::text::PageText,
    },
    Navigation {
        path: String,
        nav: super::navigation::DocumentNavigation,
    },
    Links {
        path: String,
        page: usize,
        links: Vec<super::navigation::PageLink>,
    },
    PinSvg {
        path: String,
        pin_id: String,
        svg: std::sync::Arc<String>,
        natural_width: f32,
        natural_height: f32,
    },
    PagesDeleted {
        path: String,
        pages: Vec<u16>,
    },
    PagesExtracted {
        path: String,
    },
}

/// A finished job plus its outcome. The job travels back with the result so the
/// view can tell which document/page an error belongs to.
pub type RenderResult = (RenderJob, Result<RenderOutput, String>);

/// Start the render thread once. Returns the request queue and the thread's
/// handle; every finished job is pushed to `results` for the UI thread.
///
/// Dropping the queue ends the loop, so dropping the handle detaches a thread
/// that exits by itself. Tests join it instead, so the cached documents are
/// torn down on their own thread rather than at process exit.
pub fn start(results: UnboundedSender<RenderResult>) -> (Sender<RenderJob>, JoinHandle<()>) {
    let (jobs, queue) = channel::<RenderJob>();
    let thread = std::thread::Builder::new()
        .name("lumen-pdf-mupdf".into())
        .spawn(move || run(queue, results))
        .expect("failed to start the MuPDF render thread");
    (jobs, thread)
}

fn enqueue_job(pending: &mut VecDeque<RenderJob>, job: RenderJob) {
    if matches!(
        job.kind,
        JobKind::Page(_) | JobKind::Thumb(_) | JobKind::Links(_)
    ) {
        let start = pending
            .iter()
            .rposition(|queued| {
                (queued.doc_id == job.doc_id
                    && matches!(
                        queued.kind,
                        JobKind::Close | JobKind::PrunePages { .. } | JobKind::PruneThumbs { .. }
                    ))
                    || (queued.path == job.path && matches!(queued.kind, JobKind::DeletePages(_)))
            })
            .map_or(0, |pos| pos + 1);
        if pending.iter().skip(start).any(|queued| queued == &job) {
            return;
        }
    }
    pending.push_back(job);
}

fn register_reader(readers: &mut HashMap<String, HashSet<u32>>, job: &RenderJob) {
    if job.doc_id != 0 && !job.path.is_empty() && !matches!(job.kind, JobKind::Close) {
        readers
            .entry(job.path.clone())
            .or_default()
            .insert(job.doc_id);
    }
}

fn is_render_only_job(kind: &JobKind) -> bool {
    matches!(
        kind,
        JobKind::Page(_)
            | JobKind::Thumb(_)
            | JobKind::PrunePages { .. }
            | JobKind::PruneThumbs { .. }
            | JobKind::ActivateDocument
    )
}

fn all_readers_suspended(
    readers: &HashMap<String, HashSet<u32>>,
    suspended_ids: &HashSet<u32>,
    path: &str,
) -> bool {
    readers
        .get(path)
        .is_none_or(|set| set.is_empty() || set.iter().all(|id| suspended_ids.contains(id)))
}

#[allow(clippy::too_many_arguments)]
fn receive_job(
    job: RenderJob,
    pending: &mut VecDeque<RenderJob>,
    active_doc: &mut Option<u32>,
    main_windows: &mut HashMap<u32, (usize, usize)>,
    thumb_windows: &mut HashMap<u32, (usize, usize)>,
    readers: &mut HashMap<String, HashSet<u32>>,
    suspended_ids: &mut HashSet<u32>,
    store: &mut Store,
) {
    register_reader(readers, &job);
    match job.kind {
        JobKind::SuspendRender => {
            if job.doc_id != 0 {
                suspended_ids.insert(job.doc_id);
                pending.retain(|queued| {
                    queued.doc_id != job.doc_id || !is_render_only_job(&queued.kind)
                });
                main_windows.remove(&job.doc_id);
                thumb_windows.remove(&job.doc_id);
                if *active_doc == Some(job.doc_id) {
                    *active_doc = None;
                }
                if !job.path.is_empty() && all_readers_suspended(readers, suspended_ids, &job.path)
                {
                    store.release_render_cache(&job.path);
                }
            }
        }
        JobKind::ResumeRender => {
            suspended_ids.remove(&job.doc_id);
        }
        _ => {
            if suspended_ids.contains(&job.doc_id) && is_render_only_job(&job.kind) {
                return;
            }
            enqueue_job(pending, job);
        }
    }
}

/// Apply a `Close` barrier for a single reader instance.
///
/// Discards queued jobs belonging to `close.doc_id` submitted before the close
/// barrier, removes its scheduling state, and closes the shared document cache
/// only when no other reader instance still references `close.path`.
#[allow(clippy::too_many_arguments)]
fn apply_close_reader(
    pending: &mut VecDeque<RenderJob>,
    pos: usize,
    close: &RenderJob,
    active_doc: &mut Option<u32>,
    main_windows: &mut HashMap<u32, (usize, usize)>,
    thumb_windows: &mut HashMap<u32, (usize, usize)>,
    readers: &mut HashMap<String, HashSet<u32>>,
    suspended_ids: &mut HashSet<u32>,
) -> bool {
    let mut index = 0;
    pending.retain(|job| {
        let keep = index >= pos
            || job.doc_id != close.doc_id
            || matches!(
                job.kind,
                JobKind::DeletePages(_) | JobKind::ExtractPages(_, _)
            );
        index += 1;
        keep
    });
    if *active_doc == Some(close.doc_id) {
        *active_doc = None;
    }
    main_windows.remove(&close.doc_id);
    thumb_windows.remove(&close.doc_id);
    suspended_ids.remove(&close.doc_id);
    let should_close_doc = match readers.get_mut(&close.path) {
        Some(set) => {
            set.remove(&close.doc_id);
            if set.is_empty() {
                readers.remove(&close.path);
                true
            } else {
                false
            }
        }
        None => true,
    };
    should_close_doc
}

/// Drain all queued `PrunePages` / `PruneThumbs` barriers in FIFO order,
/// discarding stale jobs submitted before each barrier outside its retention
/// window and updating the visible ranges used for priority scheduling.
fn apply_prune_barriers(
    pending: &mut VecDeque<RenderJob>,
    main_windows: &mut HashMap<u32, (usize, usize)>,
    thumb_windows: &mut HashMap<u32, (usize, usize)>,
) -> bool {
    let mut pruned_any = false;
    while let Some(pos) = pending.iter().position(|job| {
        matches!(
            job.kind,
            JobKind::PrunePages { .. } | JobKind::PruneThumbs { .. }
        )
    }) {
        pruned_any = true;
        let barrier = pending.remove(pos).unwrap();
        match barrier.kind {
            JobKind::PrunePages {
                first,
                last,
                keep_start,
                keep_end,
            } => {
                main_windows.insert(barrier.doc_id, (first, last));
                let mut index = 0;
                pending.retain(|job| {
                    let keep = index >= pos
                        || job.doc_id != barrier.doc_id
                        || match job.kind {
                            JobKind::Page(page) | JobKind::Links(page) => {
                                (keep_start..=keep_end).contains(&page)
                            }
                            _ => true,
                        };
                    if !keep && let JobKind::Page(page) = job.kind {
                        log::debug!("PDFRender doc={} kind=page page={} event=worker_prune gen={} visible={}..={} keep={}..={}",
                            job.doc_id, page + 1, job.render_generation, first + 1, last + 1, keep_start + 1, keep_end + 1);
                    }
                    index += 1;
                    keep
                });
            }
            JobKind::PruneThumbs {
                first,
                last,
                keep_start,
                keep_end,
            } => {
                thumb_windows.insert(barrier.doc_id, (first, last));
                let mut index = 0;
                pending.retain(|job| {
                    let keep = index >= pos
                        || job.doc_id != barrier.doc_id
                        || match job.kind {
                            JobKind::Thumb(page) => (keep_start..=keep_end).contains(&page),
                            _ => true,
                        };
                    if !keep && let JobKind::Thumb(page) = job.kind {
                        log::debug!("PDFRender doc={} kind=thumb page={} event=worker_prune gen={} visible={}..={} keep={}..={}",
                            job.doc_id, page + 1, job.render_generation, first + 1, last + 1, keep_start + 1, keep_end + 1);
                    }
                    index += 1;
                    keep
                });
            }
            _ => unreachable!(),
        }
    }
    pruned_any
}

/// Pick the next job index by priority: document operations, active reader's
/// visible pages / navigation / visible thumbnails, background visible pages /
/// navigation, other pages / pins, text and links, then remaining thumbnails.
fn select_next_job(
    pending: &VecDeque<RenderJob>,
    active_doc: Option<u32>,
    main_windows: &HashMap<u32, (usize, usize)>,
    thumb_windows: &HashMap<u32, (usize, usize)>,
) -> usize {
    let is_active = |job: &RenderJob| active_doc.is_some_and(|active| job.doc_id == active);
    let is_visible_page = |job: &RenderJob| {
        matches!(job.kind, JobKind::Page(page) if main_windows
            .get(&job.doc_id)
            .is_some_and(|&(first, last)| (first..=last).contains(&page)))
    };
    let is_visible_thumb = |job: &RenderJob| {
        matches!(job.kind, JobKind::Thumb(page) if thumb_windows
            .get(&job.doc_id)
            .is_some_and(|&(first, last)| (first..=last).contains(&page)))
    };
    pending
        .iter()
        .position(|job| matches!(job.kind, JobKind::Sizes | JobKind::ExtractPages(_, _)))
        .or_else(|| {
            pending
                .iter()
                .position(|job| is_active(job) && is_visible_page(job))
        })
        .or_else(|| {
            pending
                .iter()
                .position(|job| is_active(job) && matches!(job.kind, JobKind::Navigation))
        })
        .or_else(|| {
            pending
                .iter()
                .position(|job| is_active(job) && is_visible_thumb(job))
        })
        .or_else(|| {
            pending
                .iter()
                .position(|job| is_visible_page(job) || matches!(job.kind, JobKind::Navigation))
        })
        .or_else(|| {
            pending
                .iter()
                .position(|job| matches!(job.kind, JobKind::Page(_) | JobKind::PinSvg { .. }))
        })
        .or_else(|| pending.iter().position(is_visible_thumb))
        .or_else(|| {
            pending
                .iter()
                .position(|job| matches!(job.kind, JobKind::Text(_) | JobKind::Links(_)))
        })
        .unwrap_or(0)
}

/// After this many consecutive high-priority jobs, let the oldest waiting
/// low-priority job (`Text`, `Links`, or non-visible `Thumb`) run so continuous
/// scrolling cannot starve overlays or thumbnails.
const MAX_CONSECUTIVE_HIGH_PRIORITY: usize = 8;

fn is_low_priority_job(job: &RenderJob, thumb_windows: &HashMap<u32, (usize, usize)>) -> bool {
    match job.kind {
        JobKind::Text(_) | JobKind::Links(_) => true,
        JobKind::Thumb(page) => !thumb_windows
            .get(&job.doc_id)
            .is_some_and(|&(first, last)| (first..=last).contains(&page)),
        _ => false,
    }
}

fn select_next_job_fair(
    pending: &VecDeque<RenderJob>,
    active_doc: Option<u32>,
    main_windows: &HashMap<u32, (usize, usize)>,
    thumb_windows: &HashMap<u32, (usize, usize)>,
    high_priority_streak: &mut usize,
) -> usize {
    if *high_priority_streak >= MAX_CONSECUTIVE_HIGH_PRIORITY
        && let Some(low) = pending
            .iter()
            .position(|job| is_low_priority_job(job, thumb_windows))
    {
        *high_priority_streak = 0;
        return low;
    }
    let next = select_next_job(pending, active_doc, main_windows, thumb_windows);
    if pending
        .get(next)
        .is_some_and(|job| is_low_priority_job(job, thumb_windows))
    {
        *high_priority_streak = 0;
    } else if pending
        .get(next)
        .is_some_and(|job| !matches!(job.kind, JobKind::Sizes | JobKind::ExtractPages(_, _)))
    {
        *high_priority_streak = high_priority_streak.saturating_add(1);
    }
    next
}

fn run(queue: Receiver<RenderJob>, results: UnboundedSender<RenderResult>) {
    let mut store = Store::default();
    let mut pending = VecDeque::<RenderJob>::new();
    let mut active_doc: Option<u32> = None;
    let mut main_windows: HashMap<u32, (usize, usize)> = HashMap::new();
    let mut thumb_windows: HashMap<u32, (usize, usize)> = HashMap::new();
    let mut readers: HashMap<String, HashSet<u32>> = HashMap::new();
    let mut suspended_ids: HashSet<u32> = HashSet::new();
    let mut high_priority_streak = 0usize;
    let mut disconnected = false;
    loop {
        if pending.is_empty() && !disconnected {
            match queue.recv() {
                Ok(job) => {
                    receive_job(
                        job,
                        &mut pending,
                        &mut active_doc,
                        &mut main_windows,
                        &mut thumb_windows,
                        &mut readers,
                        &mut suspended_ids,
                        &mut store,
                    );
                }
                Err(_) => disconnected = true,
            }
        }
        loop {
            match queue.try_recv() {
                Ok(job) => {
                    receive_job(
                        job,
                        &mut pending,
                        &mut active_doc,
                        &mut main_windows,
                        &mut thumb_windows,
                        &mut readers,
                        &mut suspended_ids,
                        &mut store,
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        // Close is a barrier per reader instance; shared document cache is only
        // closed when the last reader referencing `close.path` leaves.
        if let Some(pos) = pending.iter().position(|job| job.kind == JobKind::Close) {
            let close = pending.remove(pos).unwrap();
            if apply_close_reader(
                &mut pending,
                pos,
                &close,
                &mut active_doc,
                &mut main_windows,
                &mut thumb_windows,
                &mut readers,
                &mut suspended_ids,
            ) {
                store.close(&close.path);
            } else if all_readers_suspended(&readers, &suspended_ids, &close.path) {
                store.release_render_cache(&close.path);
            }
            continue;
        }
        let mut handled_control = false;
        while let Some(pos) = pending
            .iter()
            .position(|job| job.kind == JobKind::ActivateDocument)
        {
            handled_control = true;
            let activate = pending.remove(pos).unwrap();
            active_doc =
                (activate.doc_id != 0 && !activate.path.is_empty()).then_some(activate.doc_id);
        }
        if (apply_prune_barriers(&mut pending, &mut main_windows, &mut thumb_windows)
            || handled_control)
            && pending.is_empty()
        {
            if disconnected {
                break;
            }
            continue;
        }
        if let Some(pos) = pending
            .iter()
            .position(|job| matches!(job.kind, JobKind::DeletePages(_)))
            && !pending
                .iter()
                .take(pos)
                .any(|job| matches!(job.kind, JobKind::ExtractPages(_, _)))
        {
            let job = pending.remove(pos).unwrap();
            if readers.get(&job.path).is_some_and(|set| set.len() > 1) {
                let outcome = Err(
                    "PDF is open in multiple readers; close other readers before deleting pages."
                        .to_owned(),
                );
                if results.send((job, outcome)).is_err() {
                    break;
                }
                continue;
            }
            pending.retain(|queued| {
                queued.path != job.path
                    || (queued.doc_id == job.doc_id && queued.epoch == job.epoch)
                    || matches!(
                        queued.kind,
                        JobKind::DeletePages(_) | JobKind::ExtractPages(_, _)
                    )
            });
            let outcome = store.render(&job);
            if outcome.is_ok() {
                main_windows.remove(&job.doc_id);
                thumb_windows.remove(&job.doc_id);
                store.close(&job.path);
            }
            if results.send((job, outcome)).is_err() {
                break;
            }
            continue;
        }
        let next = select_next_job_fair(
            &pending,
            active_doc,
            &main_windows,
            &thumb_windows,
            &mut high_priority_streak,
        );
        if let Some(job) = pending.remove(next) {
            let is_pin = matches!(job.kind, JobKind::PinSvg { .. });
            let outcome = store.render(&job);
            if is_pin && all_readers_suspended(&readers, &suspended_ids, &job.path) {
                store.release_render_cache(&job.path);
            }
            if results.send((job, outcome)).is_err() {
                break;
            }
            continue;
        }
        if disconnected {
            break;
        }
    }
}

type PageKey = (String, usize);
type RenderKey = (String, usize);

fn page_key(path: &str, page: usize) -> PageKey {
    (path.to_owned(), page)
}

fn render_key(path: &str, page: usize) -> RenderKey {
    (path.to_owned(), page)
}

/// Insert with a bounded FIFO eviction order. Pure and unit-testable; used for
/// both the document table and the rendered-page table.
fn insert_bounded<K, V>(
    map: &mut HashMap<K, V>,
    order: &mut VecDeque<K>,
    key: K,
    value: V,
    max: usize,
) where
    K: Clone + Eq + Hash,
{
    if !map.contains_key(&key) {
        order.push_back(key.clone());
    }
    map.insert(key, value);
    while order.len() > max {
        let Some(oldest) = order.pop_front() else {
            break;
        };
        map.remove(&oldest);
    }
}

#[derive(Default)]
struct Store {
    documents: HashMap<String, Document>,
    hayro_documents: HashMap<String, crate::hayro::HayroDocument>,
    pages: HashMap<RenderKey, RenderedPage>,
    page_order: VecDeque<RenderKey>,
    texts: HashMap<PageKey, super::text::PageText>,
    text_order: VecDeque<PageKey>,
}

impl Store {
    /// Release rebuildable shared render caches (Hayro document handle and rendered
    /// page SVGs) for the exact `path` while keeping MuPDF documents and extracted texts.
    fn release_render_cache(&mut self, path: &str) {
        self.hayro_documents.remove(path);
        self.pages.retain(|(key, ..), _| key != path);
        self.page_order.retain(|(key, ..)| key != path);
    }

    fn close(&mut self, path: &str) {
        self.documents.remove(path);
        self.release_render_cache(path);
        self.texts.retain(|(key, _), _| key != path);
        self.text_order.retain(|(key, _)| key != path);
    }
    fn get_or_render_page(&mut self, path: &str, page: usize) -> Result<RenderedPage, String> {
        let key = render_key(path, page);
        if let Some(hit) = self.pages.get(&key).cloned() {
            self.page_order.retain(|entry| entry != &key);
            self.page_order.push_back(key);
            return Ok(hit);
        }
        let hayro_doc = self.hayro_document(path)?;
        let rendered = crate::hayro::render_page(hayro_doc, page)?;
        self.pages
            .retain(|(document, index), _| document != path || *index != page);
        self.page_order
            .retain(|(document, index)| document != path || *index != page);
        if rendered.byte_len() <= MAX_CACHED_PAGE_BYTES {
            if !self.pages.contains_key(&key) && self.pages.len() >= MAX_CACHED_PAGES {
                if let Some(oldest) = self.page_order.front() {
                    log::debug!(
                        "PDF render cache item eviction: path={} page={}",
                        oldest.0,
                        oldest.1
                    );
                }
            }
            insert_bounded(
                &mut self.pages,
                &mut self.page_order,
                key,
                rendered.clone(),
                MAX_CACHED_PAGES,
            );
            while self
                .pages
                .values()
                .map(|page| page.byte_len())
                .sum::<usize>()
                > MAX_CACHED_PAGE_BYTES
            {
                if let Some(oldest) = self.page_order.pop_front() {
                    self.pages.remove(&oldest);
                    log::debug!(
                        "PDF render cache capacity eviction: path={} page={}",
                        oldest.0,
                        oldest.1
                    );
                } else {
                    break;
                }
            }
        }
        Ok(rendered)
    }

    fn render(&mut self, job: &RenderJob) -> Result<RenderOutput, String> {
        match job.kind {
            JobKind::Close
            | JobKind::SuspendRender
            | JobKind::ResumeRender
            | JobKind::ActivateDocument
            | JobKind::PrunePages { .. }
            | JobKind::PruneThumbs { .. } => {
                unreachable!()
            }
            JobKind::DeletePages(ref pages) => {
                // Release any cached MuPDF handle before atomic replacement and
                // operate directly on disk so a failed delete after `Close` never
                // repopulates `self.documents`.
                self.documents.remove(&job.path);
                let deleted = super::export::remove_pages(std::path::Path::new(&job.path), pages)?;
                Ok(RenderOutput::PagesDeleted {
                    path: job.path.clone(),
                    pages: deleted,
                })
            }
            JobKind::ExtractPages(ref pages, ref destination) => {
                // Run through an independent short-lived MuPDF handle so an
                // export queued before `Close` never repopulates `self.documents`.
                super::export::extract_pages(std::path::Path::new(&job.path), destination, pages)?;
                Ok(RenderOutput::PagesExtracted {
                    path: job.path.clone(),
                })
            }
            JobKind::Sizes => {
                let sizes = self.document(&job.path)?.page_sizes();
                Ok(RenderOutput::Document {
                    path: job.path.clone(),
                    sizes,
                })
            }
            JobKind::Navigation => {
                let doc = self.document(&job.path)?;
                let nav = super::navigation::DocumentNavigation {
                    links: vec![Vec::new(); doc.page_count()],
                    outline: doc.outline(),
                };
                Ok(RenderOutput::Navigation {
                    path: job.path.clone(),
                    nav,
                })
            }
            JobKind::Links(page) => {
                let links = self.document(&job.path)?.page_links(page)?;
                Ok(RenderOutput::Links {
                    path: job.path.clone(),
                    page,
                    links,
                })
            }
            JobKind::Text(page) => {
                let text = self.text_of(&job.path, page)?;
                Ok(RenderOutput::Text {
                    path: job.path.clone(),
                    page,
                    text,
                })
            }
            JobKind::PinSvg {
                page,
                ref pin_id,
                bbox,
            } => {
                let rendered = self.get_or_render_page(&job.path, page)?;
                let (cropped, natural_width, natural_height) =
                    crate::hayro::crop_svg(&rendered.svg, rendered.width, rendered.height, bbox)?;
                Ok(RenderOutput::PinSvg {
                    path: job.path.clone(),
                    pin_id: pin_id.clone(),
                    svg: std::sync::Arc::new(cropped),
                    natural_width,
                    natural_height,
                })
            }
            JobKind::Page(page) | JobKind::Thumb(page) => {
                let thumbnail = matches!(job.kind, JobKind::Thumb(_));
                let rendered = self.get_or_render_page(&job.path, page)?;
                let text = if thumbnail {
                    self.text_of(&job.path, page).ok()
                } else {
                    None
                };
                Ok(RenderOutput::Page {
                    path: job.path.clone(),
                    page,
                    rendered,
                    text,
                })
            }
        }
    }

    /// Extract zoom-independent page text in PDF natural dimensions.
    fn text_of(&mut self, path: &str, page: usize) -> Result<super::text::PageText, String> {
        let key = page_key(path, page);
        if let Some(hit) = self.texts.get(&key).cloned() {
            self.text_order.retain(|entry| entry != &key);
            self.text_order.push_back(key);
            return Ok(hit);
        }
        let text = self.document(path)?.page_text(page)?;
        insert_bounded(
            &mut self.texts,
            &mut self.text_order,
            key,
            text.clone(),
            MAX_CACHED_TEXTS,
        );
        Ok(text)
    }

    /// The parsed document for `path`, opening and caching it on first use.
    fn document(&mut self, path: &str) -> Result<&Document, String> {
        if !self.documents.contains_key(path) {
            let document = Document::open_path(path)?;
            self.documents.insert(path.to_owned(), document);
        }
        Ok(self
            .documents
            .get(path)
            .expect("document was just inserted"))
    }

    fn hayro_document(&mut self, path: &str) -> Result<&crate::hayro::HayroDocument, String> {
        if !self.hayro_documents.contains_key(path) {
            let document = crate::hayro::HayroDocument::open_path(path)?;
            self.hayro_documents.insert(path.to_owned(), document);
        }
        Ok(self
            .hayro_documents
            .get(path)
            .expect("hayro document was just inserted"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered() -> RenderedPage {
        RenderedPage {
            svg: std::sync::Arc::new("<svg></svg>".into()),
            width: 200.0,
            height: 200.0,
            page_count: 1,
        }
    }

    #[test]
    fn bounded_insert_evicts_the_oldest_key() {
        let mut map: HashMap<String, i32> = HashMap::new();
        let mut order: VecDeque<String> = VecDeque::new();
        for index in 0..5 {
            insert_bounded(&mut map, &mut order, index.to_string(), index, 3);
        }
        assert_eq!(map.len(), 3);
        assert!(!map.contains_key("0"));
        assert!(!map.contains_key("1"));
        assert_eq!(map.get("4"), Some(&4));
        assert_eq!(order.len(), 3);
    }

    #[test]
    fn bounded_insert_replacing_a_key_does_not_grow_the_order() {
        let mut map: HashMap<String, i32> = HashMap::new();
        let mut order: VecDeque<String> = VecDeque::new();
        insert_bounded(&mut map, &mut order, "a".into(), 1, 2);
        insert_bounded(&mut map, &mut order, "a".into(), 2, 2);
        insert_bounded(&mut map, &mut order, "b".into(), 3, 2);
        assert_eq!(map.get("a"), Some(&2));
        assert_eq!(order.len(), 2);
        assert_eq!(order.iter().collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn a_cached_page_skips_opening_the_document() {
        // The path deliberately does not exist: a cache miss would fail here.
        let mut store = Store::default();
        let job = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: "/definitely/not/a/real/file.pdf".into(),
            kind: JobKind::Page(0),
        };
        let expected = rendered();
        insert_bounded(
            &mut store.pages,
            &mut store.page_order,
            render_key(&job.path, 0),
            expected.clone(),
            MAX_CACHED_PAGES,
        );
        assert_eq!(
            store.render(&job).unwrap(),
            RenderOutput::Page {
                path: job.path.clone(),
                page: 0,
                rendered: expected,
                text: None,
            }
        );
        assert!(store.documents.is_empty());
    }

    #[test]
    fn close_invalidates_only_the_exact_document() {
        let mut store = Store::default();
        let first = render_key("/paper", 0);
        let second = render_key("/paper", 1);
        let other = render_key("/paper:extra", 0);
        for key in [first.clone(), second.clone(), other.clone()] {
            insert_bounded(
                &mut store.pages,
                &mut store.page_order,
                key,
                rendered(),
                MAX_CACHED_PAGES,
            );
        }
        store.close("/paper");
        assert!(!store.pages.contains_key(&first));
        assert!(!store.pages.contains_key(&second));
        assert!(store.pages.contains_key(&other));
    }

    #[test]
    fn cache_hits_refresh_lru_order() {
        let mut store = Store::default();
        for page in 0..MAX_CACHED_PAGES {
            insert_bounded(
                &mut store.pages,
                &mut store.page_order,
                render_key("/cached", page),
                rendered(),
                MAX_CACHED_PAGES,
            );
        }
        let job = RenderJob {
            doc_id: 1,
            path: "/cached".into(),
            kind: JobKind::Page(0),
            epoch: 0,
            render_generation: 0,
        };
        store.render(&job).unwrap();
        insert_bounded(
            &mut store.pages,
            &mut store.page_order,
            render_key("/cached", MAX_CACHED_PAGES),
            rendered(),
            MAX_CACHED_PAGES,
        );
        assert!(store.pages.contains_key(&render_key("/cached", 0)));
        assert!(!store.pages.contains_key(&render_key("/cached", 1)));
    }

    #[test]
    fn page_and_thumbnail_share_cached_svg() {
        let mut store = Store::default();
        let expected = rendered();
        insert_bounded(
            &mut store.pages,
            &mut store.page_order,
            render_key("/paper", 0),
            expected.clone(),
            MAX_CACHED_PAGES,
        );
        let thumb_job = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: "/paper".into(),
            kind: JobKind::Thumb(0),
        };
        match store.render(&thumb_job).unwrap() {
            RenderOutput::Page { rendered, .. } => {
                assert!(std::sync::Arc::ptr_eq(&rendered.svg, &expected.svg));
            }
            other => panic!("expected cached page for thumb, got {other:?}"),
        }
    }

    #[test]
    fn a_missing_document_reports_an_error() {
        let mut store = Store::default();
        let page = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: "/definitely/not/a/real/file.pdf".into(),
            kind: JobKind::Page(0),
        };
        assert!(
            store
                .render(&page)
                .unwrap_err()
                .contains("failed to read /definitely/not/a/real/file.pdf")
        );

        // The size-only request fails the same way.
        let sizes_only = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: "/definitely/not/a/real/file.pdf".into(),
            kind: JobKind::Sizes,
        };
        assert!(
            store
                .render(&sizes_only)
                .unwrap_err()
                .contains("failed to open PDF")
        );
    }

    /// Same hand-built one-page PDF as the `pdf_hayro` unit tests; kept local
    /// so this end-to-end check does not depend on another test module.
    fn minimal_pdf() -> Vec<u8> {
        let content = "1 0 0 rg 20 20 100 100 re f\nBT /F1 24 Tf 20 150 Td (Hello Hayro) Tj ET\n";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes(),
        );
        for offset in offsets.into_iter().skip(1) {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn worker_serves_sizes_then_pages_and_keeps_the_document_cached() {
        let dir = std::env::temp_dir().join(format!("lumen_hayro_worker_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("page.pdf");
        std::fs::write(&file, minimal_pdf()).unwrap();
        let path = file.to_string_lossy().to_string();

        let (results, mut inbox) = tokio::sync::mpsc::unbounded_channel();
        let (jobs, thread) = start(results);

        // 1. Page sizes, so the view can lay out before drawing anything.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Sizes,
        })
        .unwrap();
        match inbox
            .blocking_recv()
            .expect("worker must answer")
            .1
            .unwrap()
        {
            RenderOutput::Document { sizes, .. } => assert_eq!(sizes, vec![(200.0, 200.0)]),
            other => panic!("expected document sizes, got {other:?}"),
        }

        // 2. One page.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Page(0),
        })
        .unwrap();
        let first = match inbox
            .blocking_recv()
            .expect("worker must answer")
            .1
            .unwrap()
        {
            RenderOutput::Page { rendered, .. } => rendered,
            other => panic!("expected a page, got {other:?}"),
        };
        assert!(first.svg.len() > 0);
        assert_eq!((first.width, first.height), (200.0, 200.0));

        // 3. A repeated request returns the exact same cached Arc without re-rendering.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Page(0),
        })
        .unwrap();
        match inbox
            .blocking_recv()
            .expect("worker must answer")
            .1
            .unwrap()
        {
            RenderOutput::Page { rendered, .. } => {
                assert_eq!(rendered, first);
                assert!(std::sync::Arc::ptr_eq(&rendered.svg, &first.svg));
            }
            other => panic!("expected the cached page, got {other:?}"),
        }

        // 4. A genuinely unknown path still reports the read error.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: "/definitely/not/a/real/file.pdf".into(),
            kind: JobKind::Page(0),
        })
        .unwrap();
        assert!(
            inbox
                .blocking_recv()
                .expect("worker must answer")
                .1
                .unwrap_err()
                .contains("failed to read /definitely/not/a/real/file.pdf")
        );

        // Closing the queue ends the loop; joining tears the cached documents
        // down on the render thread instead of at process exit.
        drop(jobs);
        thread.join().expect("render thread must exit cleanly");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn worker_renders_hayro_svg_and_extracts_text() {
        let dir = std::env::temp_dir().join(format!("lumen_worker_render_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("test.pdf");
        std::fs::write(&file, super::super::tests::minimal_pdf()).unwrap();
        let path = file.to_string_lossy().to_string();

        let (results, mut inbox) = tokio::sync::mpsc::unbounded_channel();
        let (jobs, thread) = start(results);

        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Thumb(0),
        })
        .unwrap();
        let hayro_svg = match inbox
            .blocking_recv()
            .expect("worker must answer")
            .1
            .unwrap()
        {
            RenderOutput::Page { rendered, text, .. } => {
                // Non-rendering logic (text) is extracted via MuPDF
                assert!(text.is_some());
                assert!(text.unwrap().text.contains("Hello MuPDF"));
                rendered
            }
            other => panic!("expected a page, got {other:?}"),
        };
        assert!(hayro_svg.svg.contains("<svg") || hayro_svg.svg.len() > 0);

        drop(jobs);
        thread.join().unwrap();
        std::fs::remove_file(file).ok();
        std::fs::remove_dir(dir).ok();
    }

    #[test]
    fn pin_svg_reuses_cached_page_without_opening_document() {
        let mut store = Store::default();
        let path = "/definitely/not/a/real/file.pdf".to_owned();
        let cached = RenderedPage {
            svg: std::sync::Arc::new(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 400" width="200" height="400"></svg>"#
                    .into(),
            ),
            width: 200.0,
            height: 400.0,
            page_count: 1,
        };
        insert_bounded(
            &mut store.pages,
            &mut store.page_order,
            render_key(&path, 0),
            cached,
            MAX_CACHED_PAGES,
        );
        let pin_job = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::PinSvg {
                page: 0,
                pin_id: "pin-1".into(),
                bbox: [0.1, 0.2, 0.5, 0.25],
            },
        };
        match store.render(&pin_job).unwrap() {
            RenderOutput::PinSvg {
                pin_id,
                svg,
                natural_width,
                natural_height,
                ..
            } => {
                assert_eq!(pin_id, "pin-1");
                assert!(svg.contains("<svg"));
                assert!((natural_width - 100.0).abs() < 0.01);
                assert!((natural_height - 100.0).abs() < 0.01);
            }
            other => panic!("expected PinSvg output, got {other:?}"),
        }
        assert!(store.hayro_documents.is_empty());
    }

    #[test]
    fn delete_pages_invalidates_cached_document_state() {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 500] >>",
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes(),
        );
        for offset in offsets.into_iter().skip(1) {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("delete_cache.pdf");
        std::fs::write(&file, &pdf).unwrap();
        let path = file.to_string_lossy().to_string();

        let (results, mut inbox) = tokio::sync::mpsc::unbounded_channel();
        let (jobs, thread) = start(results);

        // Warm page 0 SVG cache with the original 200x300 page.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Page(0),
        })
        .unwrap();
        match inbox.blocking_recv().unwrap().1.unwrap() {
            RenderOutput::Page { rendered, .. } => {
                assert_eq!((rendered.width, rendered.height), (200.0, 300.0));
            }
            other => panic!("expected page 0, got {other:?}"),
        }

        // Delete page 0; worker must drop cached pages/docs for this path.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 1,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::DeletePages(vec![0]),
        })
        .unwrap();
        match inbox.blocking_recv().unwrap().1.unwrap() {
            RenderOutput::PagesDeleted { pages, .. } => assert_eq!(pages, vec![0]),
            other => panic!("expected PagesDeleted, got {other:?}"),
        }

        // Re-request page 0 and verify it reflects the remaining 400x500 page.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 2,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Page(0),
        })
        .unwrap();
        match inbox.blocking_recv().unwrap().1.unwrap() {
            RenderOutput::Page { rendered, .. } => {
                assert_eq!((rendered.width, rendered.height), (400.0, 500.0));
                assert_eq!(rendered.page_count, 1);
            }
            other => panic!("expected updated page 0, got {other:?}"),
        }

        drop(jobs);
        thread.join().unwrap();
    }

    fn job_for(doc_id: u32, path: &str, kind: JobKind) -> RenderJob {
        RenderJob {
            doc_id,
            path: path.to_owned(),
            kind,
            epoch: 0,
            render_generation: 0,
        }
    }

    fn job(path: &str, kind: JobKind) -> RenderJob {
        let doc_id = match path {
            "/bg.pdf" => 2,
            "/other.pdf" => 3,
            _ => 1,
        };
        job_for(doc_id, path, kind)
    }

    #[test]
    fn enqueue_dedup_does_not_swallow_jobs_across_prune_or_close_barriers() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();

        // Normal dedup without a barrier still collapses identical queued jobs.
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(20)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(20)));
        assert_eq!(pending.len(), 1);

        // Across a PrunePages barrier, re-requesting the same page must NOT be
        // deduplicated against the pre-barrier job that is about to be pruned.
        enqueue_job(
            &mut pending,
            job(
                "/doc.pdf",
                JobKind::PrunePages {
                    first: 0,
                    last: 4,
                    keep_start: 0,
                    keep_end: 4,
                },
            ),
        );
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(20)));
        assert_eq!(pending.len(), 3);

        assert!(apply_prune_barriers(
            &mut pending,
            &mut main_windows,
            &mut thumb_windows
        ));
        let remaining: Vec<_> = pending.iter().map(|j| j.kind.clone()).collect();
        assert_eq!(remaining, vec![JobKind::Page(20)]);

        // Same invariant across a Close barrier.
        pending.clear();
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(0)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Close));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(0)));
        assert_eq!(pending.len(), 3);
    }

    #[test]
    fn prune_pages_drops_stale_pages_and_links_but_preserves_text_and_other_docs() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();

        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(0)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(5)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Links(0)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Links(5)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Text(0)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Thumb(0)));
        enqueue_job(&mut pending, job("/other.pdf", JobKind::Page(0)));
        enqueue_job(
            &mut pending,
            job(
                "/doc.pdf",
                JobKind::PrunePages {
                    first: 5,
                    last: 6,
                    keep_start: 4,
                    keep_end: 8,
                },
            ),
        );
        // Submitted after the barrier: must not be dropped by the earlier barrier.
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(10)));

        assert!(apply_prune_barriers(
            &mut pending,
            &mut main_windows,
            &mut thumb_windows
        ));
        assert_eq!(main_windows.get(&1), Some(&(5, 6)));
        assert!(thumb_windows.is_empty());

        let remaining: Vec<_> = pending
            .iter()
            .map(|j| (j.path.as_str(), j.kind.clone()))
            .collect();
        assert_eq!(
            remaining,
            vec![
                ("/doc.pdf", JobKind::Page(5)),
                ("/doc.pdf", JobKind::Links(5)),
                ("/doc.pdf", JobKind::Text(0)),
                ("/doc.pdf", JobKind::Thumb(0)),
                ("/other.pdf", JobKind::Page(0)),
                ("/doc.pdf", JobKind::Page(10)),
            ]
        );
    }

    #[test]
    fn rapid_scroll_two_prune_barriers_keep_latest_window_only() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();

        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(0)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(1)));
        enqueue_job(
            &mut pending,
            job(
                "/doc.pdf",
                JobKind::PrunePages {
                    first: 1,
                    last: 2,
                    keep_start: 1,
                    keep_end: 3,
                },
            ),
        );
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(2)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(10)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(11)));
        enqueue_job(
            &mut pending,
            job(
                "/doc.pdf",
                JobKind::PrunePages {
                    first: 10,
                    last: 11,
                    keep_start: 9,
                    keep_end: 12,
                },
            ),
        );
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Thumb(0)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Thumb(15)));
        enqueue_job(
            &mut pending,
            job(
                "/doc.pdf",
                JobKind::PruneThumbs {
                    first: 14,
                    last: 16,
                    keep_start: 12,
                    keep_end: 18,
                },
            ),
        );

        assert!(apply_prune_barriers(
            &mut pending,
            &mut main_windows,
            &mut thumb_windows
        ));
        assert_eq!(main_windows.get(&1), Some(&(10, 11)));
        assert_eq!(thumb_windows.get(&1), Some(&(14, 16)));
        let remaining: Vec<_> = pending.iter().map(|j| j.kind.clone()).collect();
        assert_eq!(
            remaining,
            vec![JobKind::Page(10), JobKind::Page(11), JobKind::Thumb(15)]
        );
    }

    #[test]
    fn scheduler_prioritizes_visible_pages_and_visible_thumbs_over_text_and_links() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();
        main_windows.insert(1, (6, 7));
        thumb_windows.insert(1, (5, 6));

        for kind in [
            JobKind::Thumb(0),
            JobKind::Thumb(5),
            JobKind::Text(1),
            JobKind::Links(1),
            JobKind::Page(2),
            JobKind::Page(6),
            JobKind::Sizes,
        ] {
            enqueue_job(&mut pending, job("/doc.pdf", kind));
        }

        let mut order = Vec::new();
        while !pending.is_empty() {
            let next = select_next_job(&pending, Some(1), &main_windows, &thumb_windows);
            order.push(pending.remove(next).unwrap().kind);
        }

        assert_eq!(
            order,
            vec![
                JobKind::Sizes,
                JobKind::Page(6),
                JobKind::Thumb(5),
                JobKind::Page(2),
                JobKind::Text(1),
                JobKind::Links(1),
                JobKind::Thumb(0),
            ]
        );
    }

    #[test]
    fn navigation_is_not_starved_by_continuous_page_requests() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let thumb_windows = HashMap::new();
        main_windows.insert(1, (6, 7));

        for kind in [
            JobKind::Page(0),
            JobKind::Page(1),
            JobKind::Navigation,
            JobKind::Page(6),
        ] {
            enqueue_job(&mut pending, job("/doc.pdf", kind));
        }

        let mut order = Vec::new();
        while !pending.is_empty() {
            let next = select_next_job(&pending, Some(1), &main_windows, &thumb_windows);
            order.push(pending.remove(next).unwrap().kind);
        }

        assert_eq!(
            order,
            vec![
                JobKind::Page(6),
                JobKind::Navigation,
                JobKind::Page(0),
                JobKind::Page(1),
            ]
        );
    }

    #[test]
    fn active_document_visible_page_preempts_background_pages() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();
        main_windows.insert(2, (0, 1));
        main_windows.insert(1, (3, 4));
        thumb_windows.insert(1, (3, 4));

        enqueue_job(&mut pending, job("/bg.pdf", JobKind::Page(0)));
        enqueue_job(&mut pending, job("/bg.pdf", JobKind::Navigation));
        enqueue_job(&mut pending, job("/active.pdf", JobKind::Thumb(3)));
        enqueue_job(&mut pending, job("/active.pdf", JobKind::Page(3)));

        let mut order = Vec::new();
        while !pending.is_empty() {
            let next = select_next_job(&pending, Some(1), &main_windows, &thumb_windows);
            let item = pending.remove(next).unwrap();
            order.push((item.path, item.kind));
        }

        assert_eq!(
            order,
            vec![
                ("/active.pdf".to_owned(), JobKind::Page(3)),
                ("/active.pdf".to_owned(), JobKind::Thumb(3)),
                ("/bg.pdf".to_owned(), JobKind::Page(0)),
                ("/bg.pdf".to_owned(), JobKind::Navigation),
            ]
        );
    }

    #[test]
    fn extract_pages_after_close_does_not_repopulate_document_cache() {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 500] >>",
        ];
        let mut two_page_pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(two_page_pdf.len());
            two_page_pdf
                .extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
        }
        let xref = two_page_pdf.len();
        two_page_pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes(),
        );
        for offset in offsets.into_iter().skip(1) {
            two_page_pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        two_page_pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );

        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.pdf");
        let extracted = dir.path().join("extracted.pdf");
        std::fs::write(&source, &two_page_pdf).unwrap();
        let path = source.to_string_lossy().to_string();

        let (results, mut inbox) = tokio::sync::mpsc::unbounded_channel();
        let (jobs, thread) = start(results);

        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 1,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Sizes,
        })
        .unwrap();
        match inbox.blocking_recv().unwrap().1.unwrap() {
            RenderOutput::Document { sizes, .. } => assert_eq!(sizes.len(), 2),
            other => panic!("expected 2-page Document, got {other:?}"),
        }

        // Submit ExtractPages then Close; Close runs first while ExtractPages is
        // preserved and must not repopulate the worker's cached Document.
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 1,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::ExtractPages(vec![0], extracted.clone()),
        })
        .unwrap();
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 2,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Close,
        })
        .unwrap();
        match inbox.blocking_recv().unwrap().1.unwrap() {
            RenderOutput::PagesExtracted { .. } => {}
            other => panic!("expected PagesExtracted, got {other:?}"),
        }
        assert!(extracted.exists());

        // Replace source with a 1-page PDF; next Sizes must observe 1 page.
        std::fs::write(&source, minimal_pdf()).unwrap();
        jobs.send(RenderJob {
            doc_id: 1,
            epoch: 3,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Sizes,
        })
        .unwrap();
        match inbox.blocking_recv().unwrap().1.unwrap() {
            RenderOutput::Document { sizes, .. } => assert_eq!(sizes.len(), 1),
            other => panic!("expected 1-page Document after replacement, got {other:?}"),
        }

        drop(jobs);
        thread.join().unwrap();
    }

    #[test]
    fn pin_svg_cache_miss_populates_shared_page_cache() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pin_cache.pdf");
        std::fs::write(&file, minimal_pdf()).unwrap();
        let path = file.to_string_lossy().to_string();

        let mut store = Store::default();
        let pin1 = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::PinSvg {
                page: 0,
                pin_id: "pin-1".into(),
                bbox: [0.0, 0.0, 0.5, 0.5],
            },
        };
        assert!(matches!(
            store.render(&pin1).unwrap(),
            RenderOutput::PinSvg { .. }
        ));
        assert!(store.pages.contains_key(&render_key(&path, 0)));

        // Remove the file and drop the Hayro handle; subsequent pin and page
        // requests for page 0 must hit the shared page cache without re-opening.
        std::fs::remove_file(&file).unwrap();
        store.hayro_documents.clear();

        let pin2 = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::PinSvg {
                page: 0,
                pin_id: "pin-2".into(),
                bbox: [0.5, 0.5, 0.5, 0.5],
            },
        };
        assert!(matches!(
            store.render(&pin2).unwrap(),
            RenderOutput::PinSvg { .. }
        ));

        let page0 = RenderJob {
            doc_id: 1,
            epoch: 0,
            render_generation: 0,
            path: path.clone(),
            kind: JobKind::Page(0),
        };
        assert!(matches!(
            store.render(&page0).unwrap(),
            RenderOutput::Page { .. }
        ));
    }

    #[test]
    fn low_priority_jobs_run_after_consecutive_high_priority_streak() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let thumb_windows = HashMap::new();
        main_windows.insert(1, (0, 20));

        // Queue a waiting low-priority Text job ahead of continuous high-priority pages.
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Text(0)));
        enqueue_job(&mut pending, job("/doc.pdf", JobKind::Links(0)));
        for page in 0..(MAX_CONSECUTIVE_HIGH_PRIORITY + 2) {
            enqueue_job(&mut pending, job("/doc.pdf", JobKind::Page(page)));
        }

        let mut streak = 0usize;
        let mut picked = Vec::new();
        for _ in 0..(MAX_CONSECUTIVE_HIGH_PRIORITY + 1) {
            let next = select_next_job_fair(
                &pending,
                Some(1),
                &main_windows,
                &thumb_windows,
                &mut streak,
            );
            picked.push(pending.remove(next).unwrap().kind);
        }

        assert!(
            picked
                .iter()
                .take(MAX_CONSECUTIVE_HIGH_PRIORITY)
                .all(|kind| matches!(kind, JobKind::Page(_))),
            "first {MAX_CONSECUTIVE_HIGH_PRIORITY} picks should stay high-priority: {picked:?}"
        );
        assert_eq!(
            picked[MAX_CONSECUTIVE_HIGH_PRIORITY],
            JobKind::Text(0),
            "oldest waiting low-priority job must run after the streak cap"
        );
        assert_eq!(
            streak, 0,
            "streak must reset after serving a low-priority job"
        );
    }

    #[test]
    fn prune_barriers_are_isolated_per_reader_instance_for_same_path() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();

        enqueue_job(&mut pending, job_for(1, "/shared.pdf", JobKind::Page(1)));
        enqueue_job(&mut pending, job_for(2, "/shared.pdf", JobKind::Page(20)));
        enqueue_job(
            &mut pending,
            job_for(
                1,
                "/shared.pdf",
                JobKind::PrunePages {
                    first: 10,
                    last: 12,
                    keep_start: 10,
                    keep_end: 12,
                },
            ),
        );

        assert!(apply_prune_barriers(
            &mut pending,
            &mut main_windows,
            &mut thumb_windows
        ));
        assert_eq!(main_windows.get(&1), Some(&(10, 12)));
        assert!(!main_windows.contains_key(&2));
        let remaining: Vec<_> = pending.iter().map(|j| (j.doc_id, j.kind.clone())).collect();
        assert_eq!(remaining, vec![(2, JobKind::Page(20))]);
    }

    #[test]
    fn closing_one_reader_keeps_shared_document_open_until_last_reader_closes() {
        let mut pending = VecDeque::new();
        let mut active_doc = Some(1u32);
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();
        let mut readers = HashMap::new();
        let mut suspended_ids = HashSet::new();
        main_windows.insert(1, (0, 2));
        main_windows.insert(2, (10, 12));

        let open1 = job_for(1, "/shared.pdf", JobKind::Sizes);
        let open2 = job_for(2, "/shared.pdf", JobKind::Sizes);
        register_reader(&mut readers, &open1);
        register_reader(&mut readers, &open2);
        enqueue_job(&mut pending, job_for(1, "/shared.pdf", JobKind::Page(0)));
        enqueue_job(&mut pending, job_for(2, "/shared.pdf", JobKind::Page(10)));

        let close1 = job_for(1, "/shared.pdf", JobKind::Close);
        let close1_pos = pending.len();
        let should_close = apply_close_reader(
            &mut pending,
            close1_pos,
            &close1,
            &mut active_doc,
            &mut main_windows,
            &mut thumb_windows,
            &mut readers,
            &mut suspended_ids,
        );
        assert!(!should_close);
        assert_eq!(active_doc, None);
        assert!(!main_windows.contains_key(&1));
        assert_eq!(main_windows.get(&2), Some(&(10, 12)));
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].doc_id, 2);

        let close2 = job_for(2, "/shared.pdf", JobKind::Close);
        let close2_pos = pending.len();
        let should_close = apply_close_reader(
            &mut pending,
            close2_pos,
            &close2,
            &mut active_doc,
            &mut main_windows,
            &mut thumb_windows,
            &mut readers,
            &mut suspended_ids,
        );
        assert!(should_close);
        assert!(readers.is_empty());
        assert!(main_windows.is_empty());
    }

    #[test]
    fn registering_new_reader_before_old_close_prevents_releasing_shared_doc() {
        let mut pending = VecDeque::new();
        let mut active_doc = Some(1u32);
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();
        let mut readers = HashMap::new();
        let mut suspended_ids = HashSet::new();

        let open1 = job_for(1, "/shared.pdf", JobKind::Sizes);
        let close1 = job_for(1, "/shared.pdf", JobKind::Close);
        let open2 = job_for(2, "/shared.pdf", JobKind::Sizes);
        register_reader(&mut readers, &open1);
        register_reader(&mut readers, &close1);
        register_reader(&mut readers, &open2);
        enqueue_job(&mut pending, open2.clone());

        let should_close = apply_close_reader(
            &mut pending,
            0,
            &close1,
            &mut active_doc,
            &mut main_windows,
            &mut thumb_windows,
            &mut readers,
            &mut suspended_ids,
        );
        assert!(!should_close);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].doc_id, 2);
    }

    #[test]
    fn scheduler_prioritizes_active_reader_over_other_reader_of_same_path() {
        let mut pending = VecDeque::new();
        let mut main_windows = HashMap::new();
        let thumb_windows = HashMap::new();
        main_windows.insert(1, (0, 1));
        main_windows.insert(2, (20, 21));

        enqueue_job(&mut pending, job_for(1, "/shared.pdf", JobKind::Page(0)));
        enqueue_job(&mut pending, job_for(2, "/shared.pdf", JobKind::Page(20)));

        let next = select_next_job(&pending, Some(2), &main_windows, &thumb_windows);
        assert_eq!(pending[next].doc_id, 2);
        assert_eq!(pending[next].kind, JobKind::Page(20));
    }

    #[test]
    fn release_render_cache_keeps_texts_and_exact_path_only() {
        let mut store = Store::default();
        let path = "/a.pdf";
        let other = "/a.pdf.bak";
        insert_bounded(
            &mut store.pages,
            &mut store.page_order,
            render_key(path, 0),
            rendered(),
            MAX_CACHED_PAGES,
        );
        insert_bounded(
            &mut store.pages,
            &mut store.page_order,
            render_key(other, 0),
            rendered(),
            MAX_CACHED_PAGES,
        );
        let dummy_text = super::super::text::PageText {
            page_size: (100.0, 100.0),
            text: String::new(),
            display: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            lines: Vec::new(),
        };
        insert_bounded(
            &mut store.texts,
            &mut store.text_order,
            page_key(path, 0),
            dummy_text,
            MAX_CACHED_TEXTS,
        );

        store.release_render_cache(path);
        store.release_render_cache(path); // idempotent
        assert!(!store.pages.contains_key(&render_key(path, 0)));
        assert!(store.pages.contains_key(&render_key(other, 0)));
        assert!(store.texts.contains_key(&page_key(path, 0)));
        assert_eq!(store.page_order.len(), 1);
    }

    #[test]
    fn suspend_and_resume_sequence_drops_only_old_render_jobs() {
        let mut store = Store::default();
        let mut pending = VecDeque::new();
        let mut active_doc = Some(1u32);
        let mut main_windows = HashMap::new();
        let mut thumb_windows = HashMap::new();
        let mut readers = HashMap::new();
        let mut suspended_ids = HashSet::new();
        main_windows.insert(1, (0, 2));
        thumb_windows.insert(1, (0, 5));
        insert_bounded(
            &mut store.pages,
            &mut store.page_order,
            render_key("/shared.pdf", 0),
            rendered(),
            MAX_CACHED_PAGES,
        );

        // Two readers on same path: suspending doc 1 must keep shared cache.
        for j in [
            job_for(1, "/shared.pdf", JobKind::Sizes),
            job_for(2, "/shared.pdf", JobKind::Sizes),
            job_for(1, "/shared.pdf", JobKind::Page(0)),
            job_for(1, "/shared.pdf", JobKind::Thumb(0)),
            job_for(1, "/shared.pdf", JobKind::Text(0)),
            job_for(2, "/shared.pdf", JobKind::Page(5)),
            job_for(1, "/shared.pdf", JobKind::SuspendRender),
            job_for(1, "/shared.pdf", JobKind::Page(1)), // ignored while suspended
            job_for(1, "/shared.pdf", JobKind::ResumeRender),
            RenderJob {
                doc_id: 1,
                path: "/shared.pdf".into(),
                kind: JobKind::Page(0),
                epoch: 0,
                render_generation: 1,
            },
        ] {
            receive_job(
                j,
                &mut pending,
                &mut active_doc,
                &mut main_windows,
                &mut thumb_windows,
                &mut readers,
                &mut suspended_ids,
                &mut store,
            );
        }

        // Shared cache kept because doc 2 is still unsuspended.
        assert!(store.pages.contains_key(&render_key("/shared.pdf", 0)));
        assert_eq!(active_doc, None);
        assert!(!main_windows.contains_key(&1));
        assert!(!thumb_windows.contains_key(&1));
        assert!(!suspended_ids.contains(&1));

        // Only doc 1's Text(0), doc 2's Page(5), and doc 1's NEW Page(0, gen=1) remain.
        assert!(
            pending
                .iter()
                .any(|j| j.doc_id == 1 && j.kind == JobKind::Text(0))
        );
        assert!(
            pending
                .iter()
                .any(|j| j.doc_id == 2 && j.kind == JobKind::Page(5))
        );
        assert!(
            pending
                .iter()
                .any(|j| j.doc_id == 1 && j.kind == JobKind::Page(0) && j.render_generation == 1)
        );
        assert!(
            !pending
                .iter()
                .any(|j| j.doc_id == 1 && j.kind == JobKind::Page(1))
        );
        assert!(
            !pending
                .iter()
                .any(|j| j.doc_id == 1 && j.kind == JobKind::Thumb(0))
        );

        // Suspend doc 2 only: doc 1 is resumed so shared cache remains.
        receive_job(
            job_for(2, "/shared.pdf", JobKind::SuspendRender),
            &mut pending,
            &mut active_doc,
            &mut main_windows,
            &mut thumb_windows,
            &mut readers,
            &mut suspended_ids,
            &mut store,
        );
        assert!(store.pages.contains_key(&render_key("/shared.pdf", 0)));

        // Suspend doc 1 as well: now all readers are suspended -> shared cache released.
        receive_job(
            job_for(1, "/shared.pdf", JobKind::SuspendRender),
            &mut pending,
            &mut active_doc,
            &mut main_windows,
            &mut thumb_windows,
            &mut readers,
            &mut suspended_ids,
            &mut store,
        );
        assert!(store.pages.is_empty());
        assert!(store.page_order.is_empty());
        assert!(readers.get("/shared.pdf").is_some_and(|s| s.len() == 2));
    }
}
