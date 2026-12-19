//! 翻译领域服务（`TranslationAppService`）
//!
//! 持有底层 `TranslationService` 单例缓存，向上暴露只读引擎元信息 DTO
//! `TranslationEngineInfo`、引擎切换与翻译执行接口，避免 UI 直接依赖 `pdf_translation`。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use log::debug;
use pdf_translation::{ENGINES, TranslationService};

use crate::context::AppContext;
use crate::runtime::RUNTIME;

/// 只读翻译引擎元信息 DTO（供设置页与 PDF 阅读器展示，屏蔽 `pdf_translation::EngineInfo`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationEngineInfo {
    pub id: &'static str,
    pub limit: usize,
    pub requires_keys: &'static [&'static str],
    pub is_free: bool,
}

/// 翻译应用服务。
pub struct TranslationAppService {
    ctx: Arc<AppContext>,
    inner: Arc<Mutex<TranslationService>>,
}

impl TranslationAppService {
    #[must_use]
    pub fn new(ctx: Arc<AppContext>) -> Self {
        let engine = ctx.config_snapshot().translation.engine;
        let keys = ctx.local_state().read().unwrap().translation_keys.clone();
        let inner = Arc::new(Mutex::new(TranslationService::new(&engine, &keys)));
        Self { ctx, inner }
    }

    /// 列出全部可用翻译引擎的元信息。
    #[must_use]
    pub fn list_engines() -> Vec<TranslationEngineInfo> {
        ENGINES
            .iter()
            .map(|e| TranslationEngineInfo {
                id: e.id,
                limit: e.limit,
                requires_keys: e.requires_keys,
                is_free: e.is_free,
            })
            .collect()
    }

    /// 返回全部翻译引擎 ID 列表。
    #[must_use]
    pub fn engine_ids() -> Vec<String> {
        ENGINES.iter().map(|e| e.id.to_string()).collect()
    }

    /// 判断指定翻译引擎是否需要某个 API Key 字段。
    #[must_use]
    pub fn engine_requires_key(engine_id: &str, key_name: &str) -> bool {
        ENGINES
            .iter()
            .any(|e| e.id == engine_id && e.requires_keys.contains(&key_name))
    }

    /// 获取配置中当前选定的翻译引擎 ID。
    #[must_use]
    pub fn current_engine_id(&self) -> String {
        self.ctx.config_snapshot().translation.engine
    }

    /// 获取运行时底层 `TranslationService` 当前绑定的引擎 ID。
    #[must_use]
    pub fn active_runtime_engine_id(&self) -> &'static str {
        self.inner.lock().unwrap().engine_id()
    }

    /// 切换运行时翻译引擎（自动从 `AppContext` 读取最新凭据表）。
    pub fn switch_engine(&self, engine: &str) {
        let keys = self
            .ctx
            .local_state()
            .read()
            .unwrap()
            .translation_keys
            .clone();
        self.switch_engine_with_keys(engine, &keys);
    }

    /// 使用指定凭据表切换运行时翻译引擎。
    pub fn switch_engine_with_keys(&self, engine: &str, keys: &HashMap<String, String>) {
        self.inner.lock().unwrap().switch_engine(engine, keys);
    }

    /// 执行翻译（自动读取最新 `target_language` 配置并在后台 Tokio 运行时执行）。
    pub async fn translate(&self, text: String, force: bool) -> Result<String> {
        let (service, current_engine, target_lang) = {
            let service = self.inner.lock().unwrap().clone();
            let config = self.ctx.config_snapshot();
            (
                service,
                config.translation.engine,
                config.translation.target_language,
            )
        };
        debug!(
            "TranslationAppService: 使用引擎={}, 目标语言={}, 文本长度={}, 强制={}",
            current_engine,
            target_lang,
            text.len(),
            force
        );

        let handle =
            RUNTIME.spawn(async move { service.translate(&text, &target_lang, force).await });
        match handle.await {
            Ok(res) => res,
            Err(e) => Err(anyhow::anyhow!("Tokio translation task failed: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::Database;
    use database::state::LocalStateManager;
    use file::LocalFileManager;
    use models::local_state::AppUiState;
    use std::sync::RwLock;

    fn make_test_translation_service() -> (TranslationAppService, std::path::PathBuf) {
        let root =
            std::env::temp_dir().join(format!("lumen-trans-svc-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Arc::new(Database::new(":memory:").unwrap());
        let lsm = Arc::new(LocalStateManager::new(root.clone()));
        lsm.init().unwrap();
        let fm = LocalFileManager::new(root.join("attachments")).unwrap();
        let mut config = crate::config::default_app_config();
        config.base_dir = root.clone();
        config.attachment_path = root.join("attachments");
        let ctx = Arc::new(AppContext::new(
            db,
            Arc::new(RwLock::new(AppUiState::default())),
            lsm,
            fm,
            config,
            Arc::new(Mutex::new(None)),
        ));
        (TranslationAppService::new(ctx), root)
    }

    #[test]
    fn list_engines_exposes_metadata_and_key_requirements() {
        let engines = TranslationAppService::list_engines();
        assert!(!engines.is_empty());
        assert!(engines.iter().any(|e| e.id == "google_free" && e.is_free));
        assert!(TranslationAppService::engine_requires_key(
            "deepl_pro",
            "deepl"
        ));
        assert!(!TranslationAppService::engine_requires_key(
            "google_free",
            "deepl"
        ));
        assert_eq!(engines.len(), TranslationAppService::engine_ids().len());
    }

    #[test]
    fn switch_engine_updates_active_runtime_engine() {
        let (svc, root) = make_test_translation_service();
        svc.switch_engine("bing_free");
        assert_eq!(svc.active_runtime_engine_id(), "bing_free");

        svc.switch_engine("deepl_free");
        assert_eq!(svc.active_runtime_engine_id(), "deepl_free");

        // Unknown engine falls back safely to default first engine
        svc.switch_engine("nonexistent_engine");
        assert_eq!(svc.active_runtime_engine_id(), "google_free");

        drop(svc);
        std::fs::remove_dir_all(&root).ok();
    }
}
