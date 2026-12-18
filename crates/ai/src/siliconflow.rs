//! SiliconFlow exposes an OpenAI-compatible Chat Completions API:
//! `{api_base}/chat/completions`, Bearer auth, `choices[0].delta.content` SSE,
//! `[DONE]` to end the stream.
//!
//! The previous implementation was a copy of the Anthropic protocol
//! (`/v1/messages`, `content` blocks, a top-level `system`, and
//! `content_block_delta` events) with a hardcoded SiliconFlow URL. It ignored
//! `api_base` and could never parse a SiliconFlow response. Delegate to the
//! OpenAI backend so the configured base URL is honoured and there is only one
//! implementation of this protocol. `name()` stays "siliconflow" for logs.

use anyhow::Result;
use std::future::Future;
use std::pin::Pin;

use crate::openai::OpenAiBackend;
use crate::types::*;

pub struct SiliconFlowBackend {
    inner: OpenAiBackend,
}

impl SiliconFlowBackend {
    pub fn new(config: &AiConfig) -> Self {
        Self {
            inner: OpenAiBackend::new(config),
        }
    }
}

impl AiBackend for SiliconFlowBackend {
    fn name(&self) -> &'static str {
        "siliconflow"
    }

    fn chat(
        &self,
        messages: &[ChatMessage],
        system: Option<&str>,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
        self.inner.chat(messages, system)
    }

    fn chat_stream(
        &self,
        messages: &[ChatMessage],
        system: Option<&str>,
    ) -> Pin<Box<dyn Future<Output = Result<ChatResponseStream>> + Send>> {
        self.inner.chat_stream(messages, system)
    }
}
