use anyhow::Result;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone)]
pub struct AttachmentInfo {
    pub file_path: String,
    pub file_name: String,
    pub mime_type: Option<String>,
    pub extracted_text: Option<String>,
    pub content_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
    pub attachments: Vec<AttachmentInfo>,
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: ChatRole::User,
            content: content.into(),
            attachments: Vec::new(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: ChatRole::Assistant,
            content: content.into(),
            attachments: Vec::new(),
        }
    }

    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: ChatRole::System,
            content: content.into(),
            attachments: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    OpenAI,
    Ollama,
    Claude,
    SiliconFlow,
}

impl BackendKind {
    /// The kinds the settings UI offers, in the order shown. The string is the
    /// value persisted in `AiBackendEntry.kind`.
    pub const ALL: [(&'static str, Self); 4] = [
        ("OpenAI", Self::OpenAI),
        ("Claude", Self::Claude),
        ("Ollama", Self::Ollama),
        ("SiliconFlow", Self::SiliconFlow),
    ];

    /// `None` for an unknown kind. Callers must surface a bad configuration
    /// instead of silently talking to the wrong provider.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "openai" => Some(Self::OpenAI),
            "ollama" => Some(Self::Ollama),
            "claude" => Some(Self::Claude),
            "siliconflow" => Some(Self::SiliconFlow),
            _ => None,
        }
    }

    /// Recommended `(api_base, model)` for a freshly added backend. The base
    /// is the prefix each backend appends its own endpoint to
    /// (`/chat/completions`, `/v1/messages`, `/api/chat`).
    pub fn defaults(self) -> (&'static str, &'static str) {
        match self {
            Self::OpenAI => ("https://api.openai.com/v1", "gpt-4o-mini"),
            Self::Claude => ("https://api.anthropic.com", "claude-3-5-sonnet-latest"),
            Self::Ollama => ("http://localhost:11434", "llama3.2"),
            Self::SiliconFlow => ("https://api.siliconflow.cn/v1", "deepseek-ai/DeepSeek-V3"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub api_key: String,
    pub api_base: String,
    pub model: String,
    pub temperature: f32,
    pub max_tokens: u32,
    pub context_window: u32,
    pub enable_thinking: bool,
}

pub use models::AiBackendEntry;

impl From<&AiBackendEntry> for AiConfig {
    fn from(entry: &AiBackendEntry) -> Self {
        Self {
            api_key: entry.api_key.clone(),
            api_base: entry.api_base.clone(),
            model: entry.model.clone(),
            temperature: entry.temperature,
            max_tokens: entry.max_tokens,
            context_window: entry.context_window,
            enable_thinking: entry.enable_thinking,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_backend_entry_legacy_json_deserializes_and_converts_to_config() {
        let legacy_json = r#"{
            "name": "MyOpenAI",
            "kind": "OpenAI",
            "api_base": "https://api.openai.com/v1",
            "api_key": "sk-test",
            "model": "gpt-4o-mini"
        }"#;
        let entry: AiBackendEntry = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(entry.name, "MyOpenAI");
        assert_eq!(entry.context_window, 128000);
        assert_eq!(entry.compression_strategy, "sliding_window");
        assert!(!entry.enable_thinking);

        let cfg = AiConfig::from(&entry);
        assert_eq!(cfg.api_key, "sk-test");
        assert_eq!(cfg.api_base, "https://api.openai.com/v1");
        assert_eq!(cfg.model, "gpt-4o-mini");
        assert_eq!(cfg.temperature, entry.temperature);
        assert_eq!(cfg.max_tokens, entry.max_tokens);
        assert_eq!(cfg.context_window, 128000);
        assert!(!cfg.enable_thinking);
    }
}

use models::chat::ChatResponseChunk;

pub struct ChatResponseStream {
    rx: mpsc::UnboundedReceiver<Result<ChatResponseChunk>>,
}

impl ChatResponseStream {
    pub fn new(rx: mpsc::UnboundedReceiver<Result<ChatResponseChunk>>) -> Self {
        Self { rx }
    }
}

impl futures_core::Stream for ChatResponseStream {
    type Item = Result<ChatResponseChunk>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

pub trait AiBackend: Send + Sync {
    fn chat(
        &self,
        messages: &[ChatMessage],
        system: Option<&str>,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>>;

    fn chat_stream(
        &self,
        messages: &[ChatMessage],
        system: Option<&str>,
    ) -> Pin<Box<dyn Future<Output = Result<ChatResponseStream>> + Send>>;

    fn name(&self) -> &'static str;
}

pub struct TagInterceptor {
    tx: mpsc::UnboundedSender<Result<ChatResponseChunk>>,
    buffer: String,
    in_reasoning: bool,
    reasoning_chars: usize,
}

impl TagInterceptor {
    pub fn new(tx: mpsc::UnboundedSender<Result<ChatResponseChunk>>) -> Self {
        Self {
            tx,
            buffer: String::new(),
            in_reasoning: false,
            reasoning_chars: 0,
        }
    }

    pub fn send_chunk(&mut self, chunk: ChatResponseChunk) -> bool {
        match chunk {
            ChatResponseChunk::Reasoning(r) => {
                self.reasoning_chars += r.len();
                self.tx.send(Ok(ChatResponseChunk::Reasoning(r))).is_ok()
            }
            ChatResponseChunk::Content(c) => {
                self.buffer.push_str(&c);
                let mut processed_anything = true;
                while processed_anything {
                    processed_anything = false;
                    if !self.in_reasoning {
                        if let Some(start_idx) = self.buffer.find("<think>") {
                            log::debug!(
                                "TagInterceptor: Detected '<think>' tag. Commencing reasoning extraction."
                            );
                            let prefix = self.buffer[..start_idx].to_string();
                            if !prefix.is_empty()
                                && self
                                    .tx
                                    .send(Ok(ChatResponseChunk::Content(prefix)))
                                    .is_err()
                            {
                                return false;
                            }
                            self.in_reasoning = true;
                            self.buffer = self.buffer[start_idx + 7..].to_string();
                            processed_anything = true;
                        } else {
                            let mut pending_suffix_len = 0;
                            for prefix in &["<think", "<thin", "<thi", "<th", "<t", "<"] {
                                if self.buffer.ends_with(prefix) {
                                    pending_suffix_len = prefix.len();
                                    break;
                                }
                            }
                            let send_len = self.buffer.len() - pending_suffix_len;
                            if send_len > 0 {
                                let to_send = self.buffer[..send_len].to_string();
                                if self
                                    .tx
                                    .send(Ok(ChatResponseChunk::Content(to_send)))
                                    .is_err()
                                {
                                    return false;
                                }
                                self.buffer = self.buffer[send_len..].to_string();
                            }
                        }
                    } else {
                        if let Some(end_idx) = self.buffer.find("</think>") {
                            log::debug!(
                                "TagInterceptor: Detected '</think>' tag. Commencing content extraction."
                            );
                            let reasoning_text = self.buffer[..end_idx].to_string();
                            if !reasoning_text.is_empty() {
                                self.reasoning_chars += reasoning_text.len();
                                if self
                                    .tx
                                    .send(Ok(ChatResponseChunk::Reasoning(reasoning_text)))
                                    .is_err()
                                {
                                    return false;
                                }
                            }
                            self.in_reasoning = false;
                            self.buffer = self.buffer[end_idx + 8..].to_string();
                            processed_anything = true;
                        } else {
                            let mut pending_suffix_len = 0;
                            for prefix in &["</think", "</thin", "</thi", "</th", "</t", "</", "<"]
                            {
                                if self.buffer.ends_with(prefix) {
                                    pending_suffix_len = prefix.len();
                                    break;
                                }
                            }
                            let send_len = self.buffer.len() - pending_suffix_len;
                            if send_len > 0 {
                                let to_send = self.buffer[..send_len].to_string();
                                self.reasoning_chars += to_send.len();
                                if self
                                    .tx
                                    .send(Ok(ChatResponseChunk::Reasoning(to_send)))
                                    .is_err()
                                {
                                    return false;
                                }
                                self.buffer = self.buffer[send_len..].to_string();
                            }
                        }
                    }
                }
                true
            }
        }
    }

    pub fn finish(mut self) {
        if !self.buffer.is_empty() {
            let chunk = if self.in_reasoning {
                self.reasoning_chars += self.buffer.len();
                ChatResponseChunk::Reasoning(self.buffer.clone())
            } else {
                ChatResponseChunk::Content(self.buffer.clone())
            };
            let _ = self.tx.send(Ok(chunk));
        }
        log::debug!(
            "TagInterceptor: Stream finished. Extracted reasoning length: {} chars.",
            self.reasoning_chars
        );
    }
}
