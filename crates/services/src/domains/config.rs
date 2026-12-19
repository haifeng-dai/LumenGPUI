use std::sync::{Arc, Mutex};

use i18n::Language;
use models::config::AppConfig;

use crate::context::AppContext;
use crate::translation::TranslationAppService;

/// 非同步配置读写、语言预览与翻译引擎预览领域服务。
///
/// 同步相关配置校验与队列提交继续由 `MainApp` 委派给既有 `SyncService`。
pub struct ConfigDomainService {
    ctx: Arc<AppContext>,
    translation_service: Arc<TranslationAppService>,
    /// 设置窗口的临时语言预览。只影响 UI 读取，绝不写入正式配置或同步候选。
    language_preview: Mutex<Option<String>>,
}

impl ConfigDomainService {
    #[must_use]
    pub fn new(ctx: Arc<AppContext>, translation_service: Arc<TranslationAppService>) -> Self {
        Self {
            ctx,
            translation_service,
            language_preview: Mutex::new(None),
        }
    }

    #[must_use]
    pub fn config_snapshot(&self) -> AppConfig {
        self.ctx.config_snapshot()
    }

    /// 设置窗口中的可撤销局部预览；不持久化，也不触碰同步配置。
    pub fn preview_translation_engine(&self, engine: &str) {
        self.translation_service.switch_engine(engine);
    }

    /// 设置窗口的可撤销语言预览；不持久化，也不改变正式 `AppConfig`。
    pub fn preview_language(&self, language: &str) {
        *self.language_preview.lock().unwrap() = Some(language.to_string());
        self.ctx.notify_ui_changed();
    }

    /// 结束语言预览，恢复从正式 `AppConfig` 读取语言。
    pub fn clear_language_preview(&self) {
        *self.language_preview.lock().unwrap() = None;
        self.ctx.notify_ui_changed();
    }

    #[must_use]
    pub fn current_language(&self) -> Language {
        if let Some(language) = self.language_preview.lock().unwrap().as_deref() {
            return language.parse().unwrap_or_default();
        }
        self.ctx
            .config_snapshot()
            .ui
            .language
            .parse()
            .unwrap_or_default()
    }

    /// 将已持久化的配置应用到内存非同步状态（翻译引擎 + 配置快照 + UI 刷新）。
    pub fn apply_non_sync_config(&self, new_config: AppConfig) {
        self.translation_service
            .switch_engine(&new_config.translation.engine);
        self.ctx.set_config(new_config);
        self.ctx.notify_ui_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify::RefreshMsg;
    use models::local_state::AppUiState;
    use std::sync::RwLock;

    #[test]
    fn language_preview_overrides_current_language_without_mutating_config() {
        let root = std::env::temp_dir().join(format!("lumen-cfg-domain-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Arc::new(database::Database::new(":memory:").unwrap());
        let local_state_manager = Arc::new(database::state::LocalStateManager::new(
            root.join("state"),
        ));
        local_state_manager.init().unwrap();
        let mut config = crate::config::default_app_config();
        config.ui.language = "en".to_string();
        let (tx, mut rx) = tokio::sync::broadcast::channel::<RefreshMsg>(8);
        let ctx = Arc::new(AppContext::new(
            db,
            Arc::new(RwLock::new(AppUiState::default())),
            local_state_manager,
            file::LocalFileManager::new(root.join("attachments")).unwrap(),
            config,
            Arc::new(Mutex::new(Some(tx))),
        ));
        let translation = Arc::new(TranslationAppService::new(ctx.clone()));
        let cfg_svc = ConfigDomainService::new(ctx.clone(), translation);

        assert_eq!(cfg_svc.current_language(), Language::En);

        cfg_svc.preview_language("zh-CN");
        assert_eq!(cfg_svc.current_language(), Language::ZhCn);
        assert_eq!(ctx.config_snapshot().ui.language, "en");
        assert!(matches!(rx.try_recv(), Ok(RefreshMsg::UiChanged)));

        cfg_svc.clear_language_preview();
        assert_eq!(cfg_svc.current_language(), Language::En);
        assert!(matches!(rx.try_recv(), Ok(RefreshMsg::UiChanged)));

        let _ = std::fs::remove_dir_all(root);
    }
}
