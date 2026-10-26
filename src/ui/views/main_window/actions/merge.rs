use crate::ui::dialogs::literature_review::open_duplicate_review;
use crate::ui::notification::show_notification;
use gpui::{Window, prelude::*};
use gpui_component::notification::NotificationType;
use i18n::{I18nKey, t};

impl super::super::MainWindow {
    pub fn run_duplicate_detection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let groups = self.app.find_duplicates();
        if groups.is_empty() {
            show_notification(
                NotificationType::Info,
                t(I18nKey::NoDuplicatesFound, self.app.current_language()),
                cx,
            );
            return;
        }
        open_duplicate_review(self.app.clone(), groups, window, cx);
    }
}
