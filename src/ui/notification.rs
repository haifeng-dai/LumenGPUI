pub use gpui_component::notification::NotificationType;

use crate::app_state::config::ConfigStore;
use gpui::{App, Global, SharedString};
use log::Level;

#[derive(Clone)]
pub struct NotificationItem {
    pub ty: NotificationType,
    pub message: SharedString,
}

pub struct NotificationBus {
    pending: Vec<NotificationItem>,
}

impl Global for NotificationBus {}

impl Default for NotificationBus {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationBus {
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
        }
    }

    pub fn push(&mut self, item: NotificationItem) {
        self.pending.push(item);
    }

    pub fn drain(&mut self) -> Vec<NotificationItem> {
        std::mem::take(&mut self.pending)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotificationLevel {
    Error = 2,
    Warning = 1,
    All = 0,
}

impl NotificationLevel {
    pub fn should_show(&self, ty: NotificationType) -> bool {
        matches!(
            (self, ty),
            (NotificationLevel::Error, NotificationType::Error)
                | (
                    NotificationLevel::Warning,
                    NotificationType::Error | NotificationType::Warning
                )
                | (NotificationLevel::All, _)
        )
    }
}

pub fn level_from_config(s: &str) -> NotificationLevel {
    match s {
        "error" => NotificationLevel::Error,
        "warn" => NotificationLevel::Warning,
        _ => NotificationLevel::All,
    }
}

pub fn show_notification(ty: NotificationType, message: impl Into<SharedString>, cx: &mut App) {
    let level = {
        let store = cx.global::<ConfigStore>();
        level_from_config(&store.notification_level)
    };
    let msg: SharedString = message.into();

    let level_name = match ty {
        NotificationType::Info => "info",
        NotificationType::Success => "success",
        NotificationType::Warning => "warn",
        NotificationType::Error => "error",
    };

    let log_level = match ty {
        NotificationType::Info | NotificationType::Success => Level::Info,
        NotificationType::Warning => Level::Warn,
        NotificationType::Error => Level::Error,
    };

    let visible = level.should_show(ty);
    let event = if visible {
        "notification"
    } else {
        "notification suppressed"
    };
    log::log!(log_level, "[{event}: {level_name}] {msg}");

    if !visible {
        return;
    }

    cx.global_mut::<NotificationBus>()
        .push(NotificationItem { ty, message: msg });
}
