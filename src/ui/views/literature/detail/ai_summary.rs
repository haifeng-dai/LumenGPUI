use crate::ui::notification::show_notification;
use gpui::prelude::*;
use gpui::{AsyncApp, WeakEntity, Window};
use gpui_component::notification::NotificationType;
use log::error;
use services::ai_chat::AiSummaryEvent;

impl super::LiteratureDetailView {
    pub(super) fn generate_ai_summary(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let lit_id = match self.state.selected_ids.first() {
            Some(id) => id.clone(),
            None => return,
        };

        // 删除上一次的 AI 总结
        if let Some(last_id) = self.last_ai_summary_note_id.take() {
            let _ = self
                .app
                .literature_service
                .delete_note(&self.app.db, &last_id);
            self.notes_cache.retain(|n| n.id != last_id);
        }

        self.notes_cache.retain(|n| n.id != "ai_generating_note");

        let now = chrono::Utc::now().timestamp();
        self.notes_cache.push(models::LiteratureNote {
            id: "ai_generating_note".to_string(),
            literature_id: lit_id.clone(),
            title: "AI 总结生成中...".to_string(),
            content: "正在准备数据，请稍候...\n\n".to_string(),
            sort_order: self.notes_cache.len() as i32,
            created_at: now,
            updated_at: now,
            is_deleted: false,
            is_dirty: false,
            version: 1,
        });

        self.is_generating_summary = true;
        cx.notify();

        let app = self.app.clone();
        let mut rx = app.ai_service.stream_literature_summary(lit_id);

        let task = cx.spawn(|this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut cx = cx.clone();
            async move {
                let mut full_output = String::new();
                let mut final_result: Result<(), String> = Ok(());

                while let Some(event) = rx.recv().await {
                    match event {
                        Ok(AiSummaryEvent::ExtractingPdf) => {
                            let _ = this.update(&mut cx, |this, cx| {
                                if let Some(n) = this
                                    .notes_cache
                                    .iter_mut()
                                    .find(|n| n.id == "ai_generating_note")
                                {
                                    n.content =
                                        "正在提取 PDF 纯文本，这可能需要一点时间...\n\n"
                                            .to_string();
                                }
                                cx.notify();
                            });
                        }
                        Ok(AiSummaryEvent::Generating) => {
                            let _ = this.update(&mut cx, |this, cx| {
                                if let Some(n) = this
                                    .notes_cache
                                    .iter_mut()
                                    .find(|n| n.id == "ai_generating_note")
                                {
                                    n.content = "正在发起 AI 总结生成...\n\n".to_string();
                                }
                                cx.notify();
                            });
                        }
                        Ok(AiSummaryEvent::Chunk(text)) => {
                            full_output.push_str(&text);
                            let display_output = full_output.clone();
                            let _ = this.update(&mut cx, |this, cx| {
                                if let Some(n) = this
                                    .notes_cache
                                    .iter_mut()
                                    .find(|n| n.id == "ai_generating_note")
                                {
                                    n.content = display_output;
                                }
                                cx.notify();
                            });
                        }
                        Ok(AiSummaryEvent::Completed { note_id, .. }) => {
                            let _ = this.update(&mut cx, |this, _cx| {
                                this.last_ai_summary_note_id = Some(note_id);
                            });
                            app.notify_data_changed();
                        }
                        Err(err) => {
                            final_result = Err(err);
                            break;
                        }
                    }
                }

                let _ = this.update(&mut cx, |this, cx| {
                    this.is_generating_summary = false;
                    this.notes_cache.retain(|n| n.id != "ai_generating_note");
                    match final_result {
                        Ok(()) => {
                            this.reload_notes(cx);
                        }
                        Err(err_msg) => {
                            error!("AI 总结生成失败: {}", err_msg);
                            show_notification(
                                NotificationType::Error,
                                format!("AI 总结生成失败: {}", err_msg),
                                cx,
                            );
                            this.reload_notes(cx);
                        }
                    }
                    cx.notify();
                });
            }
        });

        self.summary_task = Some(task);
    }
}
