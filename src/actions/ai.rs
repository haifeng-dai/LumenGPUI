use std::sync::Arc;

use services::ai_chat::AiSummaryEvent;
use services::app::MainApp;

/// 启动文献 AI 摘要生成流：先删除上一次自动生成的摘要笔记，再订阅领域服务事件流。
pub fn start_literature_summary(
    app: &Arc<MainApp>,
    lit_id: String,
    previous_note_id: Option<&str>,
) -> tokio::sync::mpsc::UnboundedReceiver<Result<AiSummaryEvent, String>> {
    if let Some(last_id) = previous_note_id {
        let _ = app.literature_domain.delete_note(last_id);
    }
    app.ai_service.stream_literature_summary(lit_id)
}
