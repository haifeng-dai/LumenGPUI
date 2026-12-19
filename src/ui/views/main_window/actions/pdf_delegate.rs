use i18n::Language;
use log::{debug, error};
use services::library::PdfPersistence;
use services::pdf::{AiBackendItem, PdfInitialState, PdfReaderDelegate};
use services::translation::TranslationAppService;
use std::sync::Arc;
pub struct AppPdfDelegate {
    pub(crate) app: Arc<services::app::MainApp>,
    pub(crate) literature_id: String,
    pub(crate) pdf: PdfPersistence,
}

impl PdfReaderDelegate for AppPdfDelegate {
    fn get_initial_state(&self, id: String) -> PdfInitialState {
        let translation_original_expanded = self
            .app
            .local_state
            .read()
            .map(|s| s.translation_original_expanded)
            .unwrap_or(true);
        self.app
            .local_state_manager
            .get_pdf_state(&id)
            .ok()
            .flatten()
            .map(|s| PdfInitialState {
                page_index: s.page_index,
                zoom_level: s.zoom_level,
                offset_y: s.offset_y,
                fit_to_width: s.fit_to_width,
                auto_translate: s.auto_translate,
                is_left_sidebar_open: s.is_left_sidebar_open,
                is_right_sidebar_open: s.is_right_sidebar_open,
                left_sidebar_width: s.left_sidebar_width,
                right_sidebar_width: s.right_sidebar_width,
                translation_font_size: self.app.config.lock().unwrap().translation.font_size,
                translation_original_expanded,
            })
            .unwrap_or_else(|| PdfInitialState {
                translation_original_expanded,
                translation_font_size: self.app.config.lock().unwrap().translation.font_size,
                ..Default::default()
            })
    }

    fn save_state(
        &self,
        id: String,
        page: u16,
        zoom: f32,
        offset_y: f32,
        fit_to_width: bool,
        is_left_sidebar_open: bool,
        is_right_sidebar_open: bool,
        left_sidebar_width: f32,
        right_sidebar_width: f32,
        auto_translate: bool,
    ) {
        let lit_id = id.split("::").next().unwrap_or(&id).to_string();
        let path = self
            .app
            .db
            .get_literature(&lit_id)
            .ok()
            .flatten()
            .and_then(|l| {
                l.attachments
                    .iter()
                    .find(|a| a.is_main)
                    .map(|a| a.file_path.clone())
            })
            .unwrap_or_default();

        if let Err(e) = self.app.local_state_manager.save_pdf_state(
            &id,
            &path,
            page,
            zoom,
            offset_y,
            fit_to_width,
            is_left_sidebar_open,
            is_right_sidebar_open,
            left_sidebar_width,
            right_sidebar_width,
            auto_translate,
        ) {
            log::error!("Failed to save PDF state: {:?}", e);
        }
    }

    fn translate(
        &self,
        text: String,
        force: bool,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<String>> + Send>> {
        let translation_service = self.app.translation_service.clone();
        Box::pin(async move { translation_service.translate(text, force).await })
    }

    fn get_translation_engines(&self) -> Vec<String> {
        TranslationAppService::engine_ids()
    }

    fn set_translation_engine(&self, name: String) {
        let current = self.app.config.lock().unwrap().translation.engine.clone();
        debug!("请求切换引擎: {} -> {}", current, name);
        let mut config = self.app.config.lock().unwrap().clone();
        if config.translation.engine != name {
            debug!("条件满足，开始切换");
            config.translation.engine = name.clone();
            match self.app.update_config(config) {
                Ok(_) => {
                    let after = self.app.config.lock().unwrap().translation.engine.clone();
                    debug!("update_config 成功，切换后配置引擎: {}", after);
                }
                Err(e) => {
                    error!("update_config 失败: {}", e);
                }
            }
        } else {
            debug!("引擎未变化，跳过切换 (当前={})", current);
        }
    }

    fn current_translation_engine_id(&self) -> String {
        let id = self.app.config.lock().unwrap().translation.engine.clone();
        debug!("current_translation_engine_id 返回: {}", id);
        id
    }

    fn current_language(&self) -> Language {
        self.app.current_language()
    }

    fn set_translation_font_size(&self, size: f32) {
        let mut config = self.app.config.lock().unwrap().clone();
        if (config.translation.font_size - size).abs() > 0.01 {
            config.translation.font_size = size;
            let _ = self.app.update_config(config);
        }
    }

    fn translation_font_size(&self) -> f32 {
        let config = self.app.config.lock().unwrap();
        config.translation.font_size
    }

    fn load_annotations(&self, id: &str) -> Vec<models::Annotation> {
        self.pdf.load_annotations(&self.app.db, id)
    }

    fn save_annotation(&self, annotation: &models::Annotation) {
        self.pdf.save_annotation(&self.app.db, annotation);
    }

    fn delete_annotation(&self, id: &str) {
        self.pdf.delete_annotation(&self.app.db, id);
    }

    fn on_link_click(&self, url: String) {
        crate::ui::views::main_window::utils::open_url(&url);
    }

    fn list_notes(&self, literature_id: &str) -> Vec<models::LiteratureNote> {
        self.app
            .literature_service
            .list_notes(&self.app.db, literature_id)
    }

    fn create_note(&self, literature_id: &str, title: &str) -> Option<String> {
        let id = self
            .app
            .literature_service
            .create_note(&self.app.db, literature_id, title)?;
        self.app.notify_data_changed();
        Some(id)
    }

    fn update_note(&self, note_id: &str, title: Option<&str>, content: Option<&str>) -> bool {
        let ok = self
            .app
            .literature_service
            .update_note(&self.app.db, note_id, title, content);
        if ok {
            self.app.notify_data_changed();
        }
        ok
    }

    fn delete_note(&self, note_id: &str) -> bool {
        let ok = self
            .app
            .literature_service
            .delete_note(&self.app.db, note_id);
        if ok {
            self.app.notify_data_changed();
        }
        ok
    }

    // ── AI 对话 ─────────────────────────────────────────

    fn list_chat_sessions(&self, literature_id: &str) -> Vec<models::chat::ChatSession> {
        self.app
            .local_state_manager
            .list_chat_sessions(literature_id)
            .unwrap_or_default()
    }

    fn create_chat_session(
        &self,
        literature_id: &str,
        title: &str,
        system_prompt: &str,
    ) -> Option<String> {
        self.app
            .local_state_manager
            .create_chat_session(literature_id, title, system_prompt)
            .ok()
    }

    fn delete_chat_session(&self, session_id: &str) -> bool {
        self.app
            .local_state_manager
            .delete_chat_session(session_id)
            .unwrap_or(false)
    }

    fn update_chat_session(
        &self,
        session_id: &str,
        title: Option<&str>,
        system_prompt: Option<&str>,
    ) -> bool {
        self.app
            .local_state_manager
            .update_chat_session(session_id, title, system_prompt)
            .unwrap_or(false)
    }

    fn list_chat_messages(&self, session_id: &str) -> Vec<models::chat::ChatMessage> {
        self.app
            .local_state_manager
            .get_chat_message_chain(session_id)
            .unwrap_or_default()
    }

    fn current_literature_attachments(&self) -> Vec<models::Attachment> {
        self.app
            .attachment_service
            .literature_attachments(&self.app.db, &self.literature_id)
    }

    fn add_chat_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        attachments: &[String],
        reasoning: Option<&str>,
    ) -> Option<String> {
        self.app
            .local_state_manager
            .add_chat_message(session_id, role, content, attachments, reasoning)
            .ok()
    }

    fn add_chat_message_with_parent(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        attachments: &[String],
        reasoning: Option<&str>,
        parent_id: Option<&str>,
    ) -> Option<String> {
        self.app
            .local_state_manager
            .add_chat_message_with_parent(
                session_id,
                role,
                content,
                attachments,
                reasoning,
                parent_id,
            )
            .ok()
    }

    fn get_message_siblings(&self, message_id: &str) -> Vec<String> {
        self.app
            .local_state_manager
            .get_message_siblings(message_id)
            .unwrap_or_default()
    }

    fn switch_active_message(&self, session_id: &str, leaf_message_id: &str) -> Result<(), String> {
        self.app
            .local_state_manager
            .switch_active_message(session_id, leaf_message_id)
            .map_err(|e| e.to_string())
    }

    fn find_deepest_leaf(&self, start_message_id: &str) -> Result<String, String> {
        self.app
            .local_state_manager
            .find_deepest_leaf(start_message_id)
            .map_err(|e| e.to_string())
    }

    fn truncate_chat_messages_after(
        &self,
        session_id: &str,
        target_message_id: &str,
    ) -> Result<(), String> {
        self.app
            .local_state_manager
            .truncate_chat_messages_after(session_id, target_message_id)
            .map_err(|e| e.to_string())
    }

    fn chat_stream(
        &self,
        session_id: String,
        messages: Vec<models::chat::ChatMessage>,
        system_prompt: String,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = std::result::Result<
                        tokio::sync::mpsc::UnboundedReceiver<models::chat::ChatResponseChunk>,
                        String,
                    >,
                > + Send,
        >,
    > {
        let ai_service = self.app.ai_service.clone();
        Box::pin(async move { Ok(ai_service.chat_stream(session_id, messages, system_prompt)) })
    }

    fn list_ai_backends(&self) -> Vec<AiBackendItem> {
        self.app.ai_service.list_backend_items()
    }

    fn get_active_chat_backend(&self) -> Option<String> {
        self.app.ai_service.active_chat_backend_name()
    }

    fn set_active_chat_backend(&self, name: String) {
        let _ = self.app.ai_service.set_active_chat_backend(&name);
    }

    fn set_translation_original_expanded(&self, expanded: bool) {
        if let Ok(mut state) = self.app.local_state.write() {
            state.translation_original_expanded = expanded;
        }
        let state = self.app.local_state.read().unwrap().clone();
        let _ = self.app.local_state_manager.save_all(&state);
    }

    fn get_page_color_mode(&self) -> String {
        self.app
            .local_state
            .read()
            .map(|s| {
                s.pdf_page_color_mode
                    .clone()
                    .unwrap_or_else(|| "white".to_string())
            })
            .unwrap_or_else(|_| "white".to_string())
    }

    fn set_page_color_mode(&self, mode: String) {
        if let Ok(mut state) = self.app.local_state.write() {
            state.pdf_page_color_mode = Some(mode);
        }
        if let Ok(state) = self.app.local_state.read() {
            let _ = self.app.local_state_manager.save_all(&state);
        }
    }
}
