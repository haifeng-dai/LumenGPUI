use std::sync::Arc;

use gpui::App;
use models::config::AppConfig;
use services::app::MainApp;
use services::sync::SyncError;

use crate::app_state::config::ConfigStore;
use crate::ui::dialogs::sync_status::sync_error_text;
use crate::ui::notification::{NotificationType, show_notification};

/// 取消或关闭设置窗口时恢复初始配置、翻译引擎预览与语言预览。
pub fn restore_preview_config(app: &Arc<MainApp>, initial_config: &AppConfig, cx: &mut App) {
    cx.set_global(ConfigStore {
        inner: initial_config.clone(),
    });
    app.config_domain
        .preview_translation_engine(&initial_config.translation.engine);
    app.config_domain.clear_language_preview();
}

/// 配置提交成功后同步更新全局 `ConfigStore` 并清除临时预览。
pub fn apply_committed_ui_state(app: &Arc<MainApp>, new_config: AppConfig, cx: &mut App) {
    cx.set_global(ConfigStore { inner: new_config });
    app.config_domain.clear_language_preview();
    app.notify_ui_changed();
}

/// 监听设置提交触发的后台同步目标切换结果，并弹出完成/失败通知。
pub fn watch_sync_setup_completion(
    app: Arc<MainApp>,
    completion: tokio::sync::oneshot::Receiver<Result<(), SyncError>>,
    cx: &mut App,
) {
    show_notification(
        NotificationType::Info,
        i18n::t(
            i18n::I18nKey::SyncTargetSwitchInProgress,
            app.current_language(),
        )
        .to_string(),
        cx,
    );
    cx.spawn(async move |cx| {
        let result = completion
            .await
            .unwrap_or(Err(SyncError::SetupInterrupted));
        cx.update(|cx| match result {
            Ok(()) => show_notification(
                NotificationType::Success,
                i18n::t(i18n::I18nKey::SyncSetupComplete, app.current_language()),
                cx,
            ),
            Err(SyncError::FileSyncIncomplete) => {}
            Err(error) => show_notification(
                NotificationType::Error,
                sync_error_text(error, app.current_language()),
                cx,
            ),
        });
    })
    .detach();
}
