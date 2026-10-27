use crate::ui::dialogs::literature_review::open_duplicate_review;
use gpui::{Window, prelude::*};

impl super::super::MainWindow {
    pub fn run_duplicate_detection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        open_duplicate_review(self.app.clone(), cx.entity().downgrade(), window, cx);
    }
}
