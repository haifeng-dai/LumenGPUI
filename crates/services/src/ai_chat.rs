//! AI 后端配置、文献 AI 摘要与 PDF AI 聊天编排服务
//!
//! 职责：将原先散落在 `src/ui/` 中的 `ai::*` 编排（后端 JSON 解析/校验、
//! 文献总结 Prompt 拼装与流式写入笔记、PDF 聊天消息构建与上下文压缩）
//! 收拢回服务层，使 UI 仅消费纯数据事件与 `models::AiBackendEntry`。

use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use futures_util::{StreamExt, TryFutureExt};
use log::{debug, error};
use models::AiBackendEntry;
use models::chat::{ChatMessage as StoredChatMessage, ChatResponseChunk};
use tokio::sync::mpsc;

use crate::context::AppContext;
use crate::library::LiteratureService;
use crate::pdf::AiBackendItem;
use crate::runtime::RUNTIME;

/// `local_state.translation_keys` 中保存 AI 后端列表 JSON 的键名。
pub const AI_ENTRIES_KEY: &str = "ai.entries";
/// `local_state.translation_keys` 中保存聊天默认后端名称的键名。
pub const CHAT_ACTIVE_KEY: &str = "chat.active";
/// `local_state.translation_keys` 中保存翻译默认 AI 后端名称的键名。
pub const TRANSLATION_AI_ACTIVE_KEY: &str = "ai.active";
/// `local_state.translation_keys` 中保存聊天默认系统提示词的键名。
pub const CHAT_DEFAULT_SYSTEM_PROMPT_KEY: &str = "chat.default_system_prompt";

const SUMMARY_SYSTEM_PROMPT: &str = "你是一个精通学术论文分析的 AI 助手。请针对用户给出的文献（包含标题、摘要及提取的全文），写一份详细且条理清晰的学术总结。总结必须包含：1. 研究背景与动机（作者为什么要研究这个问题）；2. 核心方法与模型（作者是如何实现和解决这个问题的，包含哪些技术核心）；3. 关键实验结果（核心数据、结论等）；4. 主要结论与学术贡献。请用中文回答，并以清晰易读的 Markdown 格式输出。注意：必须直接输出 Markdown 纯文本，严禁在最外层使用 ```markdown ... ``` 或 ``` ... ``` 这样的代码块标记包裹整篇回答。所有数学符号、希腊字母、公式等使用 LaTeX 语法书写，公式必须且只能使用 $$ 包裹（例如 $$a^2 + b^2 = c^2$$，不要使用 \\(...\\) 或 \\[...\\] 等包裹方式），同时请避免输出复杂或多行的公式，尽量使用简单、单行的公式形式。";

/// 文献 AI 摘要流式执行事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiSummaryEvent {
    /// 正在从主 PDF 附件提取正文文本
    ExtractingPdf,
    /// 正在向 AI 后端发起流式生成请求
    Generating,
    /// 收到新的流式内容片段
    Chunk(String),
    /// 摘要生成完成并已写入文献笔记
    Completed { note_id: String, content: String },
}

/// AI 应用服务：统一管理 AI 后端配置解析、文献摘要与 PDF 聊天流。
pub struct AiAppService {
    ctx: Arc<AppContext>,
    literature_service: Arc<LiteratureService>,
}

impl AiAppService {
    #[must_use]
    pub fn new(ctx: Arc<AppContext>, literature_service: Arc<LiteratureService>) -> Self {
        Self {
            ctx,
            literature_service,
        }
    }

    /// 容错解析 `ai.entries` JSON；空串或损坏 JSON 返回空列表。
    #[must_use]
    pub fn parse_backends_json(json: &str) -> Vec<AiBackendEntry> {
        if json.trim().is_empty() {
            return Vec::new();
        }
        serde_json::from_str(json).unwrap_or_default()
    }

    /// 序列化 AI 后端列表为 JSON。
    pub fn serialize_backends(entries: &[AiBackendEntry]) -> Result<String> {
        serde_json::to_string(entries).map_err(|e| anyhow!("序列化 AI 后端列表失败: {e}"))
    }

    /// 校验单条 AI 后端配置的合法性（名称非空且类型受支持）。
    pub fn validate_backend_entry(entry: &AiBackendEntry) -> Result<()> {
        if entry.name.trim().is_empty() {
            return Err(anyhow!("AI 后端名称不能为空"));
        }
        if ai::BackendKind::from_str(&entry.kind).is_none() {
            return Err(anyhow!("不支持的 AI 后端类型: {}", entry.kind));
        }
        Ok(())
    }

    /// 从当前本地状态读取全部已配置的 AI 后端列表。
    #[must_use]
    pub fn list_backends(&self) -> Vec<AiBackendEntry> {
        let json = self
            .ctx
            .local_state()
            .read()
            .ok()
            .and_then(|s| s.translation_keys.get(AI_ENTRIES_KEY).cloned())
            .unwrap_or_default();
        Self::parse_backends_json(&json)
    }

    /// 返回面向 PDF 阅读器下拉框的精简 AI 后端摘要列表。
    #[must_use]
    pub fn list_backend_items(&self) -> Vec<AiBackendItem> {
        self.list_backends()
            .into_iter()
            .map(|e| AiBackendItem {
                name: e.name,
                kind: e.kind,
                model: e.model,
            })
            .collect()
    }

    /// 按名称查找已配置的 AI 后端。
    #[must_use]
    pub fn find_backend(&self, name: &str) -> Option<AiBackendEntry> {
        self.list_backends().into_iter().find(|e| e.name == name)
    }

    /// 读取当前激活的聊天 AI 后端名称。
    #[must_use]
    pub fn active_chat_backend_name(&self) -> Option<String> {
        self.ctx
            .local_state()
            .read()
            .ok()
            .and_then(|s| s.translation_keys.get(CHAT_ACTIVE_KEY).cloned())
            .filter(|s| !s.is_empty())
    }

    /// 设置并持久化当前激活的聊天 AI 后端名称。
    pub fn set_active_chat_backend(&self, name: &str) -> Result<()> {
        let mut local_state = self.ctx.local_state().write().unwrap();
        local_state
            .translation_keys
            .insert(CHAT_ACTIVE_KEY.to_string(), name.to_string());
        self.ctx.local_state_manager().save_all(&local_state)?;
        Ok(())
    }

    /// 读取当前激活的翻译 AI 后端名称。
    #[must_use]
    pub fn active_translation_backend_name(&self) -> Option<String> {
        self.ctx
            .local_state()
            .read()
            .ok()
            .and_then(|s| s.translation_keys.get(TRANSLATION_AI_ACTIVE_KEY).cloned())
            .filter(|s| !s.is_empty())
    }

    /// 设置并持久化当前激活的翻译 AI 后端名称。
    pub fn set_active_translation_backend(&self, name: &str) -> Result<()> {
        let mut local_state = self.ctx.local_state().write().unwrap();
        local_state
            .translation_keys
            .insert(TRANSLATION_AI_ACTIVE_KEY.to_string(), name.to_string());
        self.ctx.local_state_manager().save_all(&local_state)?;
        Ok(())
    }

    /// 校验并保存 AI 后端列表到 `local_state`。
    pub fn save_backends(&self, entries: &[AiBackendEntry]) -> Result<()> {
        for entry in entries {
            Self::validate_backend_entry(entry)?;
        }
        let json = Self::serialize_backends(entries)?;
        let mut local_state = self.ctx.local_state().write().unwrap();
        local_state
            .translation_keys
            .insert(AI_ENTRIES_KEY.to_string(), json);
        self.ctx.local_state_manager().save_all(&local_state)?;
        Ok(())
    }

    /// 解析当前用于聊天的 AI 后端配置（严格按 `chat.active` 匹配）。
    pub fn resolve_chat_backend(&self) -> Result<AiBackendEntry> {
        let entries = self.list_backends();
        let active_name = self.active_chat_backend_name().unwrap_or_default();
        entries
            .into_iter()
            .find(|e| e.name == active_name)
            .ok_or_else(|| anyhow!("未配置默认 AI 聊天模型，请在设置中配置"))
    }

    /// 解析默认后端：优先 `chat.active`，否则回退到列表第一项。
    #[must_use]
    pub fn resolve_default_backend(&self) -> Option<AiBackendEntry> {
        let entries = self.list_backends();
        let active_name = self.active_chat_backend_name().unwrap_or_default();
        entries
            .iter()
            .find(|e| e.name == active_name)
            .cloned()
            .or_else(|| entries.into_iter().next())
    }

    /// 在后台 Tokio 运行时中执行文献 AI 摘要流式生成与笔记落盘。
    ///
    /// 返回事件通道供 UI 驱动进度提示与增量渲染；落盘完成后发送
    /// `Ok(AiSummaryEvent::Completed { note_id, content })`。
    #[must_use]
    pub fn stream_literature_summary(
        &self,
        lit_id: String,
    ) -> mpsc::UnboundedReceiver<std::result::Result<AiSummaryEvent, String>> {
        let (tx, rx) = mpsc::unbounded_channel();
        let ctx = self.ctx.clone();
        let lit_service = self.literature_service.clone();

        RUNTIME.spawn(async move {
            let outcome: std::result::Result<(), String> = async {
                let lit = ctx
                    .db()
                    .get_literature(&lit_id)
                    .map_err(|e| format!("读取文献数据库失败: {e:?}"))?
                    .ok_or_else(|| "未找到指定文献".to_string())?;

                let pdf_path = lit
                    .attachments
                    .iter()
                    .find(|att| att.file_path.to_lowercase().ends_with(".pdf"))
                    .map(|att| att.file_path.clone());

                let pdf_text = if let Some(path) = pdf_path {
                    let _ = tx.send(Ok(AiSummaryEvent::ExtractingPdf));
                    Some(
                        crate::pdf::extract_text_from_pdf(&path)
                            .map_err(|e| format!("PDF 文本解析失败: {e:?}"))?,
                    )
                } else {
                    None
                };

                let _ = tx.send(Ok(AiSummaryEvent::Generating));

                let (entries, active_name) = {
                    let state = ctx.local_state().read().unwrap();
                    let entries_json = state
                        .translation_keys
                        .get(AI_ENTRIES_KEY)
                        .cloned()
                        .unwrap_or_default();
                    let active = state
                        .translation_keys
                        .get(CHAT_ACTIVE_KEY)
                        .cloned()
                        .unwrap_or_default();
                    (Self::parse_backends_json(&entries_json), active)
                };

                let entry = entries
                    .iter()
                    .find(|e| e.name == active_name)
                    .ok_or_else(|| "未配置默认 AI 聊天模型，请在设置中配置".to_string())?;

                let kind = ai::BackendKind::from_str(&entry.kind)
                    .ok_or_else(|| format!("不支持的 AI 后端类型: {}", entry.kind))?;
                let config = ai::AiConfig::from(entry);
                let service = ai::AiService::new(kind, &config);

                let mut prompt_content = format!(
                    "文献标题: {}\n摘要: {}\n",
                    lit.title,
                    lit.abstract_text.as_deref().unwrap_or("")
                );
                if let Some(text) = pdf_text {
                    prompt_content.push_str(&format!("\n正文全文:\n{text}"));
                }

                let messages = vec![ai::ChatMessage {
                    role: ai::ChatRole::User,
                    content: prompt_content,
                    attachments: Vec::new(),
                }];

                let mut stream = service
                    .chat_stream(&messages, Some(SUMMARY_SYSTEM_PROMPT))
                    .map_err(|e| format!("AI 服务请求失败: {e:?}"))
                    .await?;

                let mut full_output = String::new();
                while let Some(chunk) = stream.next().await {
                    let chunk_text = chunk.map_err(|e| format!("流传输异常: {e:?}"))?;
                    match &chunk_text {
                        ChatResponseChunk::Content(text) => {
                            log::info!(
                                "[AI Summary Chunk(detail)] Content: len={}, preview={:?}",
                                text.len(),
                                &text[..text.len().min(80)]
                            );
                            full_output.push_str(text);
                            if tx.send(Ok(AiSummaryEvent::Chunk(text.clone()))).is_err() {
                                return Ok(());
                            }
                        }
                        other => {
                            log::info!("[AI Summary Chunk(detail)] Other variant: {other:?}");
                        }
                    }
                }

                if full_output.trim().is_empty() {
                    return Err("AI 服务返回了空内容".to_string());
                }

                log::info!(
                    "[AI Summary Final(detail)] total_len={}, starts_with_code_block={}, ends_with_code_block={}, preview_end={:?}",
                    full_output.len(),
                    full_output.trim().starts_with("```"),
                    full_output.trim().ends_with("```"),
                    full_output.chars().rev().take(200).collect::<String>()
                );

                let note_id = lit_service
                    .create_note(ctx.db(), &lit_id, "AI 总结")
                    .ok_or_else(|| "创建文献笔记失败".to_string())?;

                if !lit_service.update_note(ctx.db(), &note_id, Some("AI 总结"), Some(&full_output))
                {
                    return Err("保存笔记内容失败".to_string());
                }

                let _ = tx.send(Ok(AiSummaryEvent::Completed {
                    note_id,
                    content: full_output,
                }));
                Ok(())
            }
            .await;

            if let Err(err) = outcome {
                let _ = tx.send(Err(err));
            }
        });

        rx
    }

    /// 发起 PDF 阅读器 AI 聊天流（含附件文本提取、上下文压缩与摘要持久化）。
    #[must_use]
    pub fn chat_stream(
        &self,
        session_id: String,
        messages: Vec<StoredChatMessage>,
        system_prompt: String,
    ) -> mpsc::UnboundedReceiver<ChatResponseChunk> {
        let (tx, rx) = mpsc::unbounded_channel();
        let tx_err = tx.clone();
        let ctx = self.ctx.clone();

        let handle = RUNTIME.spawn(async move {
            let (entries, active_name) = {
                let state = ctx.local_state().read().unwrap();
                let entries_json = state
                    .translation_keys
                    .get(AI_ENTRIES_KEY)
                    .cloned()
                    .unwrap_or_default();
                let active = state
                    .translation_keys
                    .get(CHAT_ACTIVE_KEY)
                    .cloned()
                    .unwrap_or_default();
                (Self::parse_backends_json(&entries_json), active)
            };

            debug!(
                "[chat_stream] entries={}, active={:?}",
                entries.len(),
                active_name
            );
            let entry = entries
                .iter()
                .find(|e| e.name == active_name)
                .ok_or_else(|| {
                    let msg = format!(
                        "未配置 AI 后端 (active={active_name:?}, entries={})",
                        entries.len()
                    );
                    debug!("[chat_stream] {msg}");
                    msg
                })?;

            debug!(
                "[chat_stream] found entry: kind={}, model={}",
                entry.kind, entry.model
            );
            let kind = ai::BackendKind::from_str(&entry.kind)
                .ok_or_else(|| format!("不支持的 AI 后端类型: {}", entry.kind))?;
            let config = ai::AiConfig::from(entry);
            let service = ai::AiService::new(kind, &config);
            let is_claude = kind == ai::BackendKind::Claude;

            let chat_msgs = build_ai_messages(messages, is_claude);
            let system = if system_prompt.is_empty() {
                None
            } else {
                Some(system_prompt.as_str())
            };

            let existing_summary = ctx
                .local_state_manager()
                .get_chat_session_summary(&session_id)
                .unwrap_or_default();

            let strategy = ai::compression::create_strategy(&entry.compression_strategy);
            let result = ai::compression::compress_messages(
                &chat_msgs,
                &system_prompt,
                kind,
                entry.context_window as usize,
                entry.max_tokens as usize,
                strategy.as_ref(),
                &existing_summary,
                &service,
            )
            .await
            .map_err(|e| e.to_string())?;

            if let Some(ref new_summary) = result.new_summary {
                let _ = ctx
                    .local_state_manager()
                    .update_chat_session_summary(&session_id, new_summary);
            }

            let mut stream = service
                .chat_stream(&result.messages, system)
                .await
                .map_err(|e| e.to_string())?;

            while let Some(chunk) = stream.next().await {
                match chunk {
                    Ok(token) => {
                        if tx.send(token).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        error!("AI chat stream error: {e}");
                        let _ = tx.send(ChatResponseChunk::Content(format!("\n[AI 流错误: {e}]")));
                        break;
                    }
                }
            }

            Ok::<_, String>(())
        });

        drop(RUNTIME.spawn(async move {
            match handle.await {
                Ok(Err(business_err)) => {
                    error!("[chat_stream] business failed: {business_err}");
                    let _ = tx_err.send(ChatResponseChunk::Content(format!(
                        "AI 错误: {business_err}"
                    )));
                }
                Err(join_err) => {
                    error!("[chat_stream] task panicked: {join_err:?}");
                    let _ = tx_err.send(ChatResponseChunk::Content(format!(
                        "AI 错误 (任务崩溃): {join_err}"
                    )));
                }
                Ok(Ok(())) => {}
            }
        }));

        rx
    }
}

fn build_ai_messages(messages: Vec<StoredChatMessage>, is_claude: bool) -> Vec<ai::ChatMessage> {
    messages
        .into_iter()
        .map(|m| {
            let is_quote = m.role == "quote";
            let role = match m.role.as_str() {
                "user" | "quote" => ai::ChatRole::User,
                "assistant" => ai::ChatRole::Assistant,
                "system" => ai::ChatRole::System,
                _ => ai::ChatRole::User,
            };
            let content = if is_quote {
                format!("[引用自文献]\n> {}", m.content)
            } else {
                m.content
            };
            let attachments: Vec<ai::AttachmentInfo> = m
                .attachments
                .iter()
                .map(|fp| {
                    let file_name = Path::new(fp)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(fp)
                        .to_string();
                    let mime_type = if fp.ends_with(".pdf") {
                        Some("application/pdf".to_string())
                    } else {
                        None
                    };
                    let extracted_text = if !is_claude {
                        crate::pdf::extract_text_from_pdf(fp).ok()
                    } else {
                        None
                    };
                    ai::AttachmentInfo {
                        file_path: fp.clone(),
                        file_name,
                        mime_type,
                        extracted_text,
                        content_bytes: None,
                    }
                })
                .collect();
            ai::ChatMessage {
                role,
                content,
                attachments,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::Database;
    use database::state::LocalStateManager;
    use file::LocalFileManager;
    use models::local_state::AppUiState;
    use std::sync::{Mutex, RwLock};

    fn make_test_ai_service() -> (AiAppService, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("lumen-ai-svc-test-{}", uuid::Uuid::new_v4()));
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
        let svc = AiAppService::new(ctx, Arc::new(LiteratureService::new()));
        (svc, root)
    }

    #[test]
    fn parse_backends_json_handles_empty_malformed_and_valid_entries() {
        assert!(AiAppService::parse_backends_json("").is_empty());
        assert!(AiAppService::parse_backends_json("not valid json").is_empty());

        let valid = r#"[{"name":"OpenAI-1","kind":"openai","api_base":"https://api.openai.com/v1","api_key":"sk-1","model":"gpt-4o-mini"}]"#;
        let parsed = AiAppService::parse_backends_json(valid);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "OpenAI-1");
        assert_eq!(parsed[0].model, "gpt-4o-mini");
    }

    #[test]
    fn validate_and_resolve_backends_roundtrip() {
        let (svc, root) = make_test_ai_service();

        let bad_kind = AiBackendEntry {
            name: "Bad".to_string(),
            kind: "unknown_provider".to_string(),
            api_base: String::new(),
            api_key: String::new(),
            model: "m".to_string(),
            temperature: 0.3,
            max_tokens: 4096,
            context_window: 4096,
            compression_strategy: "none".to_string(),
            enable_thinking: false,
        };
        assert!(AiAppService::validate_backend_entry(&bad_kind).is_err());

        let entry_a = AiBackendEntry {
            name: "Primary".to_string(),
            kind: "openai".to_string(),
            api_base: "https://api.openai.com/v1".to_string(),
            api_key: "sk-test".to_string(),
            model: "gpt-4o-mini".to_string(),
            temperature: 0.3,
            max_tokens: 4096,
            context_window: 128000,
            compression_strategy: "sliding_window".to_string(),
            enable_thinking: false,
        };
        let entry_b = AiBackendEntry {
            name: "Backup".to_string(),
            kind: "claude".to_string(),
            api_base: "https://api.anthropic.com".to_string(),
            api_key: "sk-ant".to_string(),
            model: "claude-3-5-sonnet-latest".to_string(),
            temperature: 0.3,
            max_tokens: 4096,
            context_window: 200000,
            compression_strategy: "summary".to_string(),
            enable_thinking: true,
        };

        svc.save_backends(&[entry_a.clone(), entry_b.clone()])
            .unwrap();
        assert_eq!(svc.list_backends().len(), 2);
        assert_eq!(svc.list_backend_items().len(), 2);
        // No active backend set yet -> strict resolve errors, default falls back to first
        assert!(svc.resolve_chat_backend().is_err());
        assert_eq!(
            svc.resolve_default_backend().unwrap().name,
            entry_a.name
        );

        svc.set_active_chat_backend("Backup").unwrap();
        assert_eq!(svc.active_chat_backend_name().as_deref(), Some("Backup"));
        assert_eq!(svc.resolve_chat_backend().unwrap().name, "Backup");
        assert_eq!(svc.find_backend("Primary").unwrap().model, "gpt-4o-mini");

        drop(svc);
        std::fs::remove_dir_all(&root).ok();
    }
}
