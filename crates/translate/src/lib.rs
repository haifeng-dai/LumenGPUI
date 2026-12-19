use anyhow::{Result, anyhow};
use log::{debug, error, info};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

pub mod ai_engine;
pub mod baidu;
pub mod bing_free;
pub mod deepl;
pub mod google;
pub mod google_free;
pub mod niutrans;
pub mod text_format;
pub mod youdao;

pub trait TranslationBackend: Send + Sync {
    fn translate(
        &self,
        text: &str,
        target_lang: &str,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>>;
}

pub type BackendConstructor = fn(&HashMap<String, String>) -> Arc<dyn TranslationBackend>;

pub struct EngineInfo {
    pub id: &'static str,
    pub limit: usize,
    pub requires_keys: &'static [&'static str],
    pub is_free: bool,
    pub construct: BackendConstructor,
}

fn construct_google_free(_keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(google_free::GoogleFreeBackend::new())
}

fn construct_bing_free(_keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(bing_free::BingFreeBackend::new())
}

fn construct_google(keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(google::GoogleBackend::new(
        keys.get("google").cloned().unwrap_or_default(),
    ))
}

fn construct_niutrans(keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(niutrans::NiuTransBackend::new(
        keys.get("niutrans").cloned().unwrap_or_default(),
    ))
}

fn construct_baidu(keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(baidu::BaiduBackend::new(
        keys.get("baidu").cloned().unwrap_or_default().as_str(),
    ))
}

fn construct_youdao(keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(youdao::YoudaoBackend::new(
        keys.get("youdao").cloned().unwrap_or_default().as_str(),
    ))
}

fn construct_deepl_free(keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(deepl::DeeplBackend::new(
        keys.get("deepl").cloned().unwrap_or_default(),
        false,
    ))
}

fn construct_deepl_pro(keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    Arc::new(deepl::DeeplBackend::new(
        keys.get("deepl").cloned().unwrap_or_default(),
        true,
    ))
}

fn construct_ai(keys: &HashMap<String, String>) -> Arc<dyn TranslationBackend> {
    let entries: Vec<ai::AiBackendEntry> = keys
        .get("ai.entries")
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();
    let active = keys
        .get("ai.active")
        .map(String::as_str)
        .unwrap_or_default();
    let selected = entries
        .iter()
        .find(|entry| entry.name == active)
        .or_else(|| entries.first());
    match selected {
        Some(entry) => {
            let Some(kind) = ai::BackendKind::from_str(&entry.kind) else {
                return Arc::new(ai_engine::UnconfiguredAiBackend);
            };
            Arc::new(ai_engine::AiTranslateBackend::new(
                kind,
                &ai::AiConfig::from(entry),
            ))
        }
        None => Arc::new(ai_engine::UnconfiguredAiBackend),
    }
}

pub static ENGINES: &[EngineInfo] = &[
    EngineInfo {
        id: "google_free",
        limit: 5000,
        requires_keys: &[],
        is_free: true,
        construct: construct_google_free,
    },
    EngineInfo {
        id: "bing_free",
        limit: 1000,
        requires_keys: &[],
        is_free: true,
        construct: construct_bing_free,
    },
    EngineInfo {
        id: "google",
        limit: 0,
        requires_keys: &["google"],
        is_free: false,
        construct: construct_google,
    },
    EngineInfo {
        id: "niutrans",
        limit: 0,
        requires_keys: &["niutrans"],
        is_free: false,
        construct: construct_niutrans,
    },
    EngineInfo {
        id: "baidu",
        limit: 6000,
        requires_keys: &["baidu"],
        is_free: false,
        construct: construct_baidu,
    },
    EngineInfo {
        id: "youdao",
        limit: 0,
        requires_keys: &["youdao"],
        is_free: false,
        construct: construct_youdao,
    },
    EngineInfo {
        id: "deepl_free",
        limit: 0,
        requires_keys: &["deepl"],
        is_free: true,
        construct: construct_deepl_free,
    },
    EngineInfo {
        id: "deepl_pro",
        limit: 0,
        requires_keys: &["deepl"],
        is_free: false,
        construct: construct_deepl_pro,
    },
    EngineInfo {
        id: "ai",
        limit: 0,
        requires_keys: &[],
        is_free: false,
        construct: construct_ai,
    },
];

#[derive(Clone)]
pub struct TranslationService {
    backend: Arc<dyn TranslationBackend>,
    cache: Arc<Mutex<HashMap<u64, String>>>,
    limit: usize,
    engine: &'static str,
}

impl TranslationService {
    pub fn new(engine: &str, keys: &HashMap<String, String>) -> Self {
        info!("TranslationService: 创建翻译服务, 引擎={}", engine);
        let mut this = Self {
            backend: Arc::new(google_free::GoogleFreeBackend::new()),
            cache: Arc::new(Mutex::new(HashMap::new())),
            limit: 0,
            engine: ENGINES[0].id,
        };
        this.switch_engine(engine, keys);
        this
    }

    #[cfg(test)]
    fn with_backend(
        backend: Arc<dyn TranslationBackend>,
        limit: usize,
        engine: &'static str,
    ) -> Self {
        Self {
            backend,
            cache: Arc::new(Mutex::new(HashMap::new())),
            limit,
            engine,
        }
    }

    /// 模拟引擎/凭据切换后的新后端：替换后端并分配新的缓存实例
    #[cfg(test)]
    fn switch_to_test_backend(
        &mut self,
        backend: Arc<dyn TranslationBackend>,
        limit: usize,
        engine: &'static str,
    ) {
        self.backend = backend;
        self.limit = limit;
        self.engine = engine;
        self.cache = Arc::new(Mutex::new(HashMap::new()));
    }

    /// 与 `translate` 相同的缓存键规则（测试用）
    #[cfg(test)]
    fn cache_key(text: &str, target_lang: &str) -> u64 {
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        target_lang.hash(&mut h);
        h.finish()
    }

    /// 按与 `translate` 相同的键规则读取缓存条目
    #[cfg(test)]
    fn cached_result(&self, text: &str, target_lang: &str) -> Option<String> {
        self.cache
            .lock()
            .unwrap()
            .get(&Self::cache_key(text, target_lang))
            .cloned()
    }

    /// 当前绑定的引擎 id（日志与诊断用）
    #[must_use]
    pub fn engine_id(&self) -> &'static str {
        self.engine
    }

    /// 当前缓存条目数
    #[must_use]
    pub fn cache_len(&self) -> usize {
        self.cache.lock().unwrap().len()
    }

    pub fn switch_engine(&mut self, engine: &str, keys: &HashMap<String, String>) {
        info!(
            "TranslationService: 切换引擎, 新引擎={}, keys_in_hash={:?}",
            engine,
            keys.keys().collect::<Vec<_>>(),
        );
        let info = ENGINES
            .iter()
            .find(|e| e.id == engine)
            .unwrap_or_else(|| &ENGINES[0]);
        self.backend = (info.construct)(keys);
        self.limit = info.limit;
        self.engine = info.id;
        self.cache = Arc::new(Mutex::new(HashMap::new()));
    }

    pub async fn translate(&self, text: &str, target_lang: &str, force: bool) -> Result<String> {
        if text.is_empty() {
            return Ok(String::new());
        }

        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        target_lang.hash(&mut h);
        let key = h.finish();
        if !force {
            let cache = self.cache.lock().unwrap();
            if let Some(cached) = cache.get(&key) {
                return Ok(cached.clone());
            }
        }

        debug!(
            "TranslationService: 翻译, 目标语言={}, 文本长度={}",
            target_lang,
            text.len()
        );

        let result_cap = text.len();
        let parts = if self.limit > 0 && text.len() > self.limit {
            split_text(text, self.limit)
        } else {
            vec![text.to_string()]
        };

        let mut result = String::with_capacity(result_cap);
        let mut errors: Vec<String> = Vec::new();

        for (i, part) in parts.iter().enumerate() {
            match self.backend.translate(part, target_lang).await {
                Ok(translated) => result.push_str(&translated),
                Err(e) => {
                    error!(
                        "TranslationService: [第{}/{}段翻译失败: {}]",
                        i + 1,
                        parts.len(),
                        e
                    );
                    let msg = format!("\n[第{}段翻译失败]", i + 1);
                    result.push_str(&msg);
                    errors.push(e.to_string());
                }
            }
        }

        if errors.is_empty() {
            debug!("TranslationService: 翻译完成, 结果长度={}", result.len());
            let mut cache = self.cache.lock().unwrap();
            // 普通请求仅在键仍缺失时填充：跨 PDF 共享缓存时，迟到的普通
            // 结果不得覆盖并发强制重译已写入的新结果；强制重译无条件更新。
            // 容量检查只放在本次允许写入的分支内——否则迟到的普通请求会在
            // 无写入权限时触发清空，连带丢弃强制重译刚写入的条目。
            if force || !cache.contains_key(&key) {
                if cache.len() >= 500 {
                    cache.clear();
                }
                cache.insert(key, result.clone());
            }
            Ok(result)
        } else if errors.len() < parts.len() {
            debug!(
                "TranslationService: 翻译完成(部分), 失败={}/{}",
                errors.len(),
                parts.len()
            );
            Ok(result)
        } else {
            Err(anyhow!(
                "所有 {} 段翻译均失败: {}",
                parts.len(),
                errors.join("; ")
            ))
        }
    }
}

/// 按 `limit` 字节拆分文本，优先在合适断点处拆分
fn split_text(text: &str, limit: usize) -> Vec<String> {
    if text.len() <= limit {
        return vec![text.to_string()];
    }
    let mut parts = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let remaining = &text[start..];
        if remaining.len() <= limit {
            parts.push(remaining.to_string());
            break;
        }
        let end = find_break(remaining, limit);
        parts.push(remaining[..end].to_string());
        start += end;
    }
    parts
}

const ABBREVIATIONS: &[&str] = &[
    "Co", "Corp", "Dept", "Dr", "Eq", "Eqs", "Est", "Fig", "Inc", "Jr", "Ltd", "Mr", "Mrs", "Ms",
    "Prof", "Sec", "Sr", "St", "Vol", "approx", "avg", "ca", "cf", "dept", "e.g", "est", "et al",
    "etc", "i.e", "inc", "max", "min", "ref", "viz", "vs",
];

fn is_abbreviation(s: &str, dot_before: usize) -> bool {
    let before = &s[..dot_before];
    ABBREVIATIONS.iter().any(|abbr| {
        if !before.ends_with(abbr) {
            return false;
        }
        let start = dot_before.saturating_sub(abbr.len());
        start == 0 || !s[..start].chars().last().is_some_and(|c| c.is_alphabetic())
    })
}

/// 在 `lim` 字节内找到最佳断点（从高优到低优查找）
fn find_break(s: &str, lim: usize) -> usize {
    let max = s
        .char_indices()
        .take_while(|(i, _)| *i <= lim)
        .last()
        .map(|(i, _)| i)
        .unwrap_or(0);
    let search = &s[..max];
    for pat in &["\n\n", "\n", "。", "！", "？"] {
        if let Some(pos) = search.rfind(pat) {
            return pos + pat.len();
        }
    }
    if let Some(pos) = search.rfind(". ")
        && !is_abbreviation(search, pos)
    {
        return pos + 2;
    }
    for pat in &["! ", "? ", " "] {
        if let Some(pos) = search.rfind(pat) {
            return pos + pat.len();
        }
    }
    max
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 每次都成功、结果随调用次数变化的后端
    struct VaryingBackend {
        calls: AtomicUsize,
    }

    impl TranslationBackend for VaryingBackend {
        fn translate(
            &self,
            text: &str,
            target_lang: &str,
        ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            let text = text.to_string();
            let target_lang = target_lang.to_string();
            Box::pin(async move { Ok(format!("v{n}:{target_lang}:{text}")) })
        }
    }

    /// 前 `fail_first` 次失败、之后成功的后端
    struct FailFirstBackend {
        fail_first: AtomicUsize,
        calls: AtomicUsize,
    }

    impl TranslationBackend for FailFirstBackend {
        fn translate(
            &self,
            text: &str,
            _target_lang: &str,
        ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            let remaining = self.fail_first.load(Ordering::SeqCst);
            if call < remaining {
                return Box::pin(async { Err(anyhow!("backend boom")) });
            }
            let text = text.to_string();
            Box::pin(async move { Ok(text) })
        }
    }

    fn service_with(backend: VaryingBackend) -> TranslationService {
        TranslationService::with_backend(Arc::new(backend), 0, "test_engine")
    }

    #[tokio::test]
    async fn repeated_requests_hit_cache() {
        let service = service_with(VaryingBackend {
            calls: AtomicUsize::new(0),
        });

        let first = service.translate("hello", "en", false).await.unwrap();
        assert_eq!(first, "v0:en:hello");
        assert_eq!(service.cache_len(), 1);

        // 相同原文 + 目标语言：命中缓存，后端不再调用
        let second = service.translate("hello", "en", false).await.unwrap();
        assert_eq!(second, first);
        assert_eq!(service.cache_len(), 1);

        // 原文或目标语言不同：视为不同条目
        service.translate("hello", "ja", false).await.unwrap();
        service.translate("world", "en", false).await.unwrap();
        assert_eq!(service.cache_len(), 3);
    }

    #[tokio::test]
    async fn force_retranslation_bypasses_cache_and_updates_entry() {
        let service = service_with(VaryingBackend {
            calls: AtomicUsize::new(0),
        });
        let first = service.translate("hello", "en", false).await.unwrap();
        assert_eq!(first, "v0:en:hello");

        // 强制重译：跳过后端缓存查询，成功后更新该条结果
        let forced = service.translate("hello", "en", true).await.unwrap();
        assert_eq!(forced, "v1:en:hello");
        assert_eq!(service.cache_len(), 1);

        // 后续普通请求命中更新后的结果
        let again = service.translate("hello", "en", false).await.unwrap();
        assert_eq!(again, "v1:en:hello");
    }

    #[tokio::test]
    async fn failures_are_not_cached_and_retry_succeeds() {
        let service = TranslationService::with_backend(
            Arc::new(FailFirstBackend {
                fail_first: AtomicUsize::new(1),
                calls: AtomicUsize::new(0),
            }),
            0,
            "test_engine",
        );

        // 失败：返回错误且不写入缓存
        let err = service.translate("hello", "en", false).await;
        assert!(err.is_err());
        assert_eq!(service.cache_len(), 0);

        // 重试：后端恢复后成功并写入缓存
        let ok = service.translate("hello", "en", false).await.unwrap();
        assert_eq!(ok, "hello");
        assert_eq!(service.cache_len(), 1);

        // 再次请求命中成功结果
        let hit = service.translate("hello", "en", false).await.unwrap();
        assert_eq!(hit, "hello");
    }

    #[tokio::test]
    async fn switch_engine_clears_cache() {
        let mut service = service_with(VaryingBackend {
            calls: AtomicUsize::new(0),
        });
        service.translate("hello", "en", false).await.unwrap();
        assert_eq!(service.cache_len(), 1);

        // 引擎/凭据变化触发 switch_engine：旧结果不可再命中
        service.switch_engine("google_free", &HashMap::new());
        assert_eq!(service.cache_len(), 0);
        assert_eq!(service.engine_id(), "google_free");
    }

    #[tokio::test]
    async fn empty_text_short_circuits() {
        let service = service_with(VaryingBackend {
            calls: AtomicUsize::new(0),
        });
        assert_eq!(service.translate("", "en", false).await.unwrap(), "");
        assert_eq!(service.cache_len(), 0);
    }

    /// 每次调用挂起，直到测试通过 `release(index)` 放行，用于控制完成顺序
    struct GatedBackend {
        calls: AtomicUsize,
        releases: Mutex<HashMap<usize, tokio::sync::oneshot::Sender<()>>>,
    }

    impl GatedBackend {
        fn gate_count(&self) -> usize {
            self.releases.lock().unwrap().len()
        }

        fn release(&self, index: usize) {
            if let Some(tx) = self.releases.lock().unwrap().remove(&index) {
                let _ = tx.send(());
            }
        }
    }

    impl TranslationBackend for GatedBackend {
        fn translate(
            &self,
            text: &str,
            target_lang: &str,
        ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
            let index = self.calls.fetch_add(1, Ordering::SeqCst);
            let (tx, rx) = tokio::sync::oneshot::channel();
            self.releases.lock().unwrap().insert(index, tx);
            let text = text.to_string();
            let target_lang = target_lang.to_string();
            Box::pin(async move {
                // 发送端被 drop（如测试中止）也视为放行
                let _ = rx.await;
                Ok(format!("out{index}:{target_lang}:{text}"))
            })
        }
    }

    #[tokio::test]
    async fn late_normal_request_does_not_overwrite_forced_result() {
        let backend = Arc::new(GatedBackend {
            calls: AtomicUsize::new(0),
            releases: Mutex::new(HashMap::new()),
        });
        let service = TranslationService::with_backend(backend.clone(), 0, "test_engine");

        // 先发的普通请求（call 0）未命中后挂起在后端
        let normal = tokio::spawn({
            let service = service.clone();
            async move { service.translate("same", "en", false).await.unwrap() }
        });
        // 后发的强制重译（call 1）跳过缓存并挂起
        let forced = tokio::spawn({
            let service = service.clone();
            async move { service.translate("same", "en", true).await.unwrap() }
        });
        while backend.gate_count() < 2 {
            tokio::task::yield_now().await;
        }

        // 强制重译先完成并写入缓存
        backend.release(1);
        let forced_out = forced.await.unwrap();
        assert_eq!(forced_out, "out1:en:same");

        // 先发的普通请求后完成：结果正常返回，但不得覆盖强制重译写入的条目
        backend.release(0);
        let normal_out = normal.await.unwrap();
        assert_eq!(normal_out, "out0:en:same");

        assert_eq!(service.cache_len(), 1);
        assert_eq!(
            service.cached_result("same", "en").as_deref(),
            Some("out1:en:same")
        );
    }

    #[tokio::test]
    async fn late_normal_request_at_capacity_does_not_clear_cache() {
        let backend = Arc::new(GatedBackend {
            calls: AtomicUsize::new(0),
            releases: Mutex::new(HashMap::new()),
        });
        let service = TranslationService::with_backend(backend.clone(), 0, "test_engine");

        // 预填 499 条：强制重译写入后恰好达到 500 上限
        {
            let mut cache = service.cache.lock().unwrap();
            for i in 0..499 {
                cache.insert(
                    TranslationService::cache_key(&format!("filler{i}"), "en"),
                    format!("filler{i}"),
                );
            }
        }
        assert_eq!(service.cache_len(), 499);

        let normal = tokio::spawn({
            let service = service.clone();
            async move { service.translate("race", "en", false).await.unwrap() }
        });
        let forced = tokio::spawn({
            let service = service.clone();
            async move { service.translate("race", "en", true).await.unwrap() }
        });
        while backend.gate_count() < 2 {
            tokio::task::yield_now().await;
        }

        // 强制重译先完成，把新键写成第 500 条
        backend.release(1);
        let forced_out = forced.await.unwrap();
        assert_eq!(forced_out, "out1:en:race");
        assert_eq!(service.cache_len(), 500);

        // 迟到的普通请求后完成：同键已有结果，既不得写入，
        // 也不得借容量分支清空强制重译刚写入的条目
        backend.release(0);
        let normal_out = normal.await.unwrap();
        assert_eq!(normal_out, "out0:en:race");

        assert_eq!(service.cache_len(), 500);
        assert_eq!(
            service.cached_result("race", "en").as_deref(),
            Some("out1:en:race")
        );
        assert_eq!(
            service.cached_result("filler0", "en").as_deref(),
            Some("filler0")
        );
    }

    #[tokio::test]
    async fn switched_backend_cannot_hit_previous_results() {
        let mut service = service_with(VaryingBackend {
            calls: AtomicUsize::new(0),
        });
        service.translate("hello", "en", false).await.unwrap();
        assert_eq!(
            service.cached_result("hello", "en").as_deref(),
            Some("v0:en:hello")
        );

        // 引擎/凭据切换后的新后端：同键请求必须落到新后端而非旧缓存
        service.switch_to_test_backend(
            Arc::new(VaryingBackend {
                calls: AtomicUsize::new(42),
            }),
            0,
            "new_engine",
        );
        let fresh = service.translate("hello", "en", false).await.unwrap();
        assert_eq!(fresh, "v42:en:hello");
        assert_eq!(service.engine_id(), "new_engine");
    }

    #[tokio::test]
    async fn pre_switch_clone_writes_do_not_reach_new_cache() {
        let mut service = service_with(VaryingBackend {
            calls: AtomicUsize::new(0),
        });
        // 切换前取得的实例持有旧缓存 Arc
        let stale = service.clone();
        service.switch_to_test_backend(
            Arc::new(VaryingBackend {
                calls: AtomicUsize::new(0),
            }),
            0,
            "new_engine",
        );

        // 旧实例迟到完成只写入旧缓存，新实例缓存不受影响
        stale.translate("hello", "en", false).await.unwrap();
        assert_eq!(stale.cache_len(), 1);
        assert_eq!(service.cache_len(), 0);
    }
}
