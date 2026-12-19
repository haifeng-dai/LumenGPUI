use std::collections::HashSet;
use std::sync::Arc;

use gpui::{App, AsyncApp};
use gpui_component::notification::NotificationType;
use i18n::{I18nKey, Language, tf};
use log::error;
use services::app::MainApp;
use services::feed::SubscriptionRefreshResult;

use crate::ui::notification::show_notification;

/// 手动刷新单个订阅源。
pub fn refresh_feed(app: &Arc<MainApp>, feed_id: &str) {
    if let Err(e) = app.subscription_domain.refresh_feed(feed_id) {
        error!("手动刷新订阅失败: {e}");
    }
}

/// 刷新所有订阅源并逐条展示成功/失败通知。
pub fn refresh_all_subscriptions(app: &Arc<MainApp>, lang: Language, cx: &mut App) {
    match app.subscription_domain.refresh_all_subscriptions() {
        Ok(mut rx) => {
            cx.spawn(async move |cx: &mut AsyncApp| {
                while let Some(r) = rx.recv().await {
                    cx.update(|app| match r {
                        SubscriptionRefreshResult::Ok { name } => {
                            show_notification(
                                NotificationType::Success,
                                tf(I18nKey::SubscriptionUpdated, lang, &[name.as_str()]),
                                app,
                            );
                        }
                        SubscriptionRefreshResult::Err { name, error } => {
                            show_notification(
                                NotificationType::Error,
                                tf(
                                    I18nKey::SubscriptionUpdateFailed,
                                    lang,
                                    &[name.as_str(), error.as_str()],
                                ),
                                app,
                            );
                        }
                    });
                }
            })
            .detach();
        }
        Err(e) => {
            error!("手动刷新所有订阅失败: {e}");
        }
    }
}

/// 添加或更新订阅源。
pub fn save_feed(
    app: &Arc<MainApp>,
    feed_id: Option<String>,
    name: String,
    url: String,
    interval: u32,
) {
    let is_edit = feed_id.is_some();
    let res = if let Some(fid) = feed_id {
        app.subscription_domain
            .update_feed(fid, name, url, interval)
    } else {
        app.subscription_domain.add_feed(name, url, interval)
    };
    if let Err(e) = res {
        error!("{}订阅失败: {e}", if is_edit { "更新" } else { "添加" });
    }
}

/// 删除订阅源。
pub fn delete_feed(app: &Arc<MainApp>, feed_id: &str) {
    if let Err(e) = app.subscription_domain.delete_feed(feed_id) {
        error!("删除订阅失败: {e}");
    }
}

/// 原子导入订阅项到文献库，并在指定时归入目标文件夹。
pub fn import_feed_item_to_folder(app: &Arc<MainApp>, item_id: &str, folder_id: Option<&str>) {
    if let Err(e) = app
        .subscription_domain
        .import_feed_item_to_folder(item_id, folder_id)
    {
        error!("添加到文献库失败: {e}");
    }
}

/// 切换单条订阅项的已读/未读状态。
pub fn toggle_feed_item_read(app: &Arc<MainApp>, item_id: &str, is_read: bool) {
    let mut selected = HashSet::new();
    selected.insert(item_id.to_string());
    if let Err(e) = app
        .subscription_domain
        .smart_toggle_feed_items_read(item_id, !is_read, &selected)
    {
        error!("更新已读状态失败: {e}");
    }
}
