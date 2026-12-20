use super::raster::{RgbaKey, compute_target_size, rasterize_and_tint};
use gpui::{App, EntityId, Global, RenderImage, SvgRenderer, WeakEntity};
use gpui_component::text::TextViewState;
use latex::typeset::{MathLayout, MathMetrics, MathMode, TypesetEngine};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::{Arc, mpsc};
use std::thread;

const MAX_LAYOUT_CACHE_ENTRIES: usize = 256;
const MAX_LAYOUT_CACHE_BYTES: usize = 16 * 1024 * 1024;
const MAX_IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_FAILED_CACHE_ENTRIES: usize = 256;
const MAX_IN_FLIGHT_REQUESTS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LayoutKey {
    pub latex: Arc<str>,
    pub mode: MathMode,
}

impl LayoutKey {
    pub fn new(raw_latex: &str, mode: MathMode) -> Self {
        Self {
            latex: Arc::from(raw_latex.trim()),
            mode,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImageKey {
    pub layout: LayoutKey,
    pub font_size_bits: u32,
    pub scale_factor_bits: u32,
    pub color: RgbaKey,
}

impl ImageKey {
    pub fn new(layout: LayoutKey, font_size: f32, scale_factor: f32, color: RgbaKey) -> Self {
        // Normalize -0.0 and tiny float noise via canonical bit encoding.
        let q_font = (font_size * 100.0).round() / 100.0;
        let q_scale = (scale_factor * 100.0).round() / 100.0;
        Self {
            layout,
            font_size_bits: if q_font == 0.0 { 0 } else { q_font.to_bits() },
            scale_factor_bits: if q_scale == 0.0 { 0 } else { q_scale.to_bits() },
            color,
        }
    }

    pub fn font_size(&self) -> f32 {
        f32::from_bits(self.font_size_bits)
    }

    pub fn scale_factor(&self) -> f32 {
        f32::from_bits(self.scale_factor_bits)
    }
}

/// Prepared formula image with logical layout metrics ready for GPUI rendering.
#[derive(Clone)]
pub struct RenderedFormula {
    pub image: Arc<RenderImage>,
    pub metrics: MathMetrics,
}

/// Result returned when querying the main-thread image cache.
pub enum FormulaLookup {
    Ready(RenderedFormula),
    Pending,
    Failed,
}

#[derive(Clone)]
struct ViewWaiter {
    entity_id: EntityId,
    weak_state: WeakEntity<TextViewState>,
    content_version: u64,
}

/// Registration metadata provided by a view when requesting a formula image.
#[derive(Clone)]
pub struct RequestContext {
    pub entity_id: EntityId,
    pub weak_state: WeakEntity<TextViewState>,
    pub content_version: u64,
}

struct RenderRequest {
    key: ImageKey,
}

enum RenderOutcome {
    Ready {
        key: ImageKey,
        rendered: RenderedFormula,
        bytes: usize,
    },
    CompileFailed {
        key: ImageKey,
        reason: String,
    },
    RasterFailed {
        key: ImageKey,
        reason: String,
    },
}

struct LruEntry<V> {
    value: V,
    bytes: usize,
    last_used: u64,
}

struct ByteBoundedLru<K, V> {
    entries: HashMap<K, LruEntry<V>>,
    max_entries: Option<usize>,
    max_bytes: usize,
    current_bytes: usize,
    tick: u64,
}

impl<K: Eq + Hash, V> ByteBoundedLru<K, V> {
    fn new(max_entries: Option<usize>, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries,
            max_bytes,
            current_bytes: 0,
            tick: 0,
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    fn get(&mut self, key: &K) -> Option<&V> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(key)?;
        entry.last_used = tick;
        Some(&entry.value)
    }

    fn contains(&mut self, key: &K) -> bool {
        let tick = self.next_tick();
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_used = tick;
            true
        } else {
            false
        }
    }
}

impl<K: Eq + Hash + Clone, V> ByteBoundedLru<K, V> {
    fn evict_cloned(&mut self) {
        while self.current_bytes > self.max_bytes
            || self.max_entries.is_some_and(|max| self.entries.len() > max)
        {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest_key) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.bytes);
            }
        }
    }

    fn insert_bounded(&mut self, key: K, value: V, bytes: usize) {
        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.bytes);
        }
        if bytes > self.max_bytes {
            return;
        }
        let tick = self.next_tick();
        self.current_bytes = self.current_bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            LruEntry {
                value,
                bytes,
                last_used: tick,
            },
        );
        self.evict_cloned();
    }
}

struct WorkerHandle {
    tx: mpsc::Sender<RenderRequest>,
}

/// Application-level GPUI service coordinating asynchronous math compilation, rasterization,
/// deduplication, and bounded caching.
pub struct MathRenderService {
    worker: Option<WorkerHandle>,
    images: ByteBoundedLru<ImageKey, RenderedFormula>,
    failed_compiles: ByteBoundedLru<LayoutKey, ()>,
    failed_rasters: ByteBoundedLru<ImageKey, ()>,
    in_flight: HashSet<ImageKey>,
    waiters: HashMap<ImageKey, Vec<ViewWaiter>>,
    deferred_waiters: HashMap<EntityId, ViewWaiter>,
    coalesced_requests: u64,
    total_submitted: u64,
    total_completed: u64,
    version_tracker: HashMap<EntityId, u64>,
}

impl Global for MathRenderService {}

impl Default for MathRenderService {
    fn default() -> Self {
        Self::new()
    }
}

impl MathRenderService {
    pub fn new() -> Self {
        Self {
            worker: None,
            images: ByteBoundedLru::new(None, MAX_IMAGE_CACHE_BYTES),
            failed_compiles: ByteBoundedLru::new(Some(MAX_FAILED_CACHE_ENTRIES), usize::MAX),
            failed_rasters: ByteBoundedLru::new(Some(MAX_FAILED_CACHE_ENTRIES), usize::MAX),
            in_flight: HashSet::new(),
            waiters: HashMap::new(),
            deferred_waiters: HashMap::new(),
            coalesced_requests: 0,
            total_submitted: 0,
            total_completed: 0,
            version_tracker: HashMap::new(),
        }
    }

    /// Record the latest active content version for a view entity so stale async completions
    /// are ignored after content switches.
    pub fn set_view_version(entity_id: EntityId, version: u64, cx: &mut App) {
        if cx.has_global::<Self>() {
            cx.global_mut::<Self>()
                .version_tracker
                .insert(entity_id, version);
        }
    }

    /// Clean up version tracking and waiter registrations for a released `TextViewState` while
    /// preserving shared in-flight tasks and caches for other live views.
    pub fn forget_view(entity_id: EntityId, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let svc = cx.global_mut::<Self>();
        svc.version_tracker.remove(&entity_id);
        svc.deferred_waiters.remove(&entity_id);
        svc.waiters.retain(|_, list| {
            list.retain(|w| w.entity_id != entity_id);
            !list.is_empty()
        });
        log::debug!(
            "static_math: forget_view remaining_versions={} waiters={} deferred={} in_flight={}",
            svc.version_tracker.len(),
            svc.waiters.len(),
            svc.deferred_waiters.len(),
            svc.in_flight.len()
        );
    }

    /// Look up a rendered formula image in the main-thread cache, or enqueue a background job
    /// on cache miss. Never blocks the UI thread.
    pub fn lookup_or_request(
        key: ImageKey,
        req_ctx: RequestContext,
        cx: &mut App,
    ) -> FormulaLookup {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::new());
        }

        let need_spawn = {
            let svc = cx.global_mut::<Self>();
            // Only seed version_tracker when absent; subsequent content switches update it via
            // `set_view_version`, preventing a stale plugin frame from overwriting a newer version.
            svc.version_tracker
                .entry(req_ctx.entity_id)
                .or_insert(req_ctx.content_version);

            if let Some(rendered) = svc.images.get(&key) {
                return FormulaLookup::Ready(rendered.clone());
            }
            if svc.failed_compiles.contains(&key.layout) || svc.failed_rasters.contains(&key) {
                return FormulaLookup::Failed;
            }
            if svc.in_flight.contains(&key) {
                svc.coalesced_requests = svc.coalesced_requests.saturating_add(1);
                svc.register_waiter(&key, &req_ctx);
                return FormulaLookup::Pending;
            }
            if svc.in_flight.len() >= MAX_IN_FLIGHT_REQUESTS {
                svc.deferred_waiters.insert(
                    req_ctx.entity_id,
                    ViewWaiter {
                        entity_id: req_ctx.entity_id,
                        weak_state: req_ctx.weak_state,
                        content_version: req_ctx.content_version,
                    },
                );
                return FormulaLookup::Pending;
            }
            svc.worker.is_none()
        };

        if need_spawn {
            let renderer = cx.svg_renderer();
            Self::start_worker(renderer, cx);
        }

        let svc = cx.global_mut::<Self>();
        if let Some(worker) = &svc.worker {
            if worker.tx.send(RenderRequest { key: key.clone() }).is_ok() {
                svc.in_flight.insert(key.clone());
                svc.total_submitted = svc.total_submitted.saturating_add(1);
                svc.register_waiter(&key, &req_ctx);
                return FormulaLookup::Pending;
            }
            log::warn!("static_math: worker channel closed while submitting request");
            svc.worker = None;
        }
        FormulaLookup::Failed
    }

    fn register_waiter(&mut self, key: &ImageKey, ctx: &RequestContext) {
        let entry = self.waiters.entry(key.clone()).or_default();
        if !entry
            .iter()
            .any(|w| w.entity_id == ctx.entity_id && w.content_version == ctx.content_version)
        {
            entry.push(ViewWaiter {
                entity_id: ctx.entity_id,
                weak_state: ctx.weak_state.clone(),
                content_version: ctx.content_version,
            });
        }
    }

    fn start_worker(renderer: SvgRenderer, cx: &mut App) {
        let (req_tx, req_rx) = mpsc::channel::<RenderRequest>();
        let (res_tx, mut res_rx) = tokio::sync::mpsc::unbounded_channel::<RenderOutcome>();

        let spawned = thread::Builder::new()
            .name("math-typeset".into())
            .spawn(move || run_worker(req_rx, res_tx, renderer));

        if let Err(err) = spawned {
            log::error!("static_math: failed to spawn worker thread: {err}");
            return;
        }

        cx.global_mut::<Self>().worker = Some(WorkerHandle { tx: req_tx });

        // Drain completed outcomes on the main thread and coalesce view invalidations.
        cx.spawn(async move |cx| {
            while let Some(first) = res_rx.recv().await {
                let mut batch = vec![first];
                while let Ok(next) = res_rx.try_recv() {
                    batch.push(next);
                }
                let _ = cx.update(|cx| {
                    Self::handle_outcomes(batch, cx);
                });
            }
        })
        .detach();
    }

    fn handle_outcomes(outcomes: Vec<RenderOutcome>, cx: &mut App) {
        let to_notify: Vec<WeakEntity<TextViewState>> = {
            if !cx.has_global::<Self>() {
                return;
            }
            let svc = cx.global_mut::<Self>();
            let mut notify_map: HashMap<EntityId, WeakEntity<TextViewState>> = HashMap::new();

            for outcome in outcomes {
                svc.total_completed = svc.total_completed.saturating_add(1);
                let key = match outcome {
                    RenderOutcome::Ready {
                        key,
                        rendered,
                        bytes,
                    } => {
                        svc.images.insert_bounded(key.clone(), rendered, bytes);
                        key
                    }
                    RenderOutcome::CompileFailed { key, reason } => {
                        log::debug!("static_math: compile failed ({reason})");
                        svc.failed_compiles
                            .insert_bounded(key.layout.clone(), (), 1);
                        key
                    }
                    RenderOutcome::RasterFailed { key, reason } => {
                        log::debug!("static_math: raster failed ({reason})");
                        svc.failed_rasters.insert_bounded(key.clone(), (), 1);
                        key
                    }
                };

                svc.in_flight.remove(&key);

                if let Some(waiters) = svc.waiters.remove(&key) {
                    for w in waiters {
                        let current_ver = svc.version_tracker.get(&w.entity_id).copied();
                        if current_ver == Some(w.content_version) {
                            notify_map.entry(w.entity_id).or_insert(w.weak_state);
                        }
                    }
                }
            }

            if svc.in_flight.len() < MAX_IN_FLIGHT_REQUESTS && !svc.deferred_waiters.is_empty() {
                let deferred = std::mem::take(&mut svc.deferred_waiters);
                for (id, w) in deferred {
                    let current_ver = svc.version_tracker.get(&id).copied();
                    if current_ver == Some(w.content_version) {
                        notify_map.entry(id).or_insert(w.weak_state);
                    }
                }
            }

            log::debug!(
                "static_math: submitted={} completed={} coalesced={} in_flight={} img_cache_bytes={}",
                svc.total_submitted,
                svc.total_completed,
                svc.coalesced_requests,
                svc.in_flight.len(),
                svc.images.current_bytes
            );

            notify_map.into_values().collect()
        };

        for weak in to_notify {
            let _ = weak.update(cx, |state, cx| {
                state.invalidate_inline_layout(cx);
            });
        }
    }
}

fn run_worker(
    req_rx: mpsc::Receiver<RenderRequest>,
    res_tx: tokio::sync::mpsc::UnboundedSender<RenderOutcome>,
    renderer: SvgRenderer,
) {
    let mut engine: Option<TypesetEngine> = match TypesetEngine::new() {
        Ok(engine) => Some(engine),
        Err(err) => {
            log::error!("static_math: failed to initialize TypesetEngine: {err}");
            None
        }
    };

    let mut layout_cache: ByteBoundedLru<LayoutKey, Arc<MathLayout>> =
        ByteBoundedLru::new(Some(MAX_LAYOUT_CACHE_ENTRIES), MAX_LAYOUT_CACHE_BYTES);
    let mut compile_count: u64 = 0;
    let mut raster_count: u64 = 0;

    while let Ok(req) = req_rx.recv() {
        let key = req.key;

        let layout = if let Some(cached) = layout_cache.get(&key.layout) {
            Arc::clone(cached)
        } else {
            let Some(eng) = engine.as_mut() else {
                let _ = res_tx.send(RenderOutcome::CompileFailed {
                    key,
                    reason: "TypesetEngine unavailable".into(),
                });
                continue;
            };
            compile_count = compile_count.saturating_add(1);
            match eng.render(&key.layout.latex, key.layout.mode) {
                Ok(layout) => {
                    let svg_bytes = layout.svg.len();
                    let arc = Arc::new(layout);
                    layout_cache.insert_bounded(key.layout.clone(), Arc::clone(&arc), svg_bytes);
                    arc
                }
                Err(err) => {
                    let _ = res_tx.send(RenderOutcome::CompileFailed {
                        key,
                        reason: err.to_string(),
                    });
                    continue;
                }
            }
        };

        let metrics = layout.metrics(key.font_size());
        let Some(target) = compute_target_size(metrics.width, metrics.height, key.scale_factor())
        else {
            let _ = res_tx.send(RenderOutcome::RasterFailed {
                key,
                reason: "invalid target dimensions".into(),
            });
            continue;
        };

        raster_count = raster_count.saturating_add(1);
        match rasterize_and_tint(&renderer, &layout, target, key.color) {
            Ok((image, bytes)) => {
                let _ = res_tx.send(RenderOutcome::Ready {
                    key,
                    rendered: RenderedFormula { image, metrics },
                    bytes,
                });
            }
            Err(reason) => {
                let _ = res_tx.send(RenderOutcome::RasterFailed { key, reason });
            }
        }

        if raster_count % 50 == 0 {
            log::debug!(
                "static_math worker: compiles={compile_count} rasters={raster_count} layout_cache_bytes={}",
                layout_cache.current_bytes
            );
        }
    }
}
