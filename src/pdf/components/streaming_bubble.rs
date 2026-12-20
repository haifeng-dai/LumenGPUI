use components::IconName;
use gpui::prelude::*;
use gpui::{Context, Task, Window, div, px};
use gpui_component::text::TextViewStyle;
use gpui_component::{ActiveTheme, Icon, h_flex, label::Label, v_flex};
use i18n::{I18nKey, Language};
use std::time::{Duration, Instant};

pub const CHAT_BODY_FONT_SIZE: gpui::Pixels = px(14.);
pub const CHAT_REASONING_FONT_SIZE: gpui::Pixels = px(13.);
const PUBLISH_INTERVAL: Duration = Duration::from_millis(50);

pub(crate) fn chat_body_style() -> TextViewStyle {
    TextViewStyle::default().heading_font_size(|level, _| match level {
        1 => CHAT_BODY_FONT_SIZE + px(8.),
        2 => CHAT_BODY_FONT_SIZE + px(6.),
        3 => CHAT_BODY_FONT_SIZE + px(4.),
        4 => CHAT_BODY_FONT_SIZE + px(2.),
        _ => CHAT_BODY_FONT_SIZE + px(1.),
    })
}

pub(crate) fn chat_reasoning_style() -> TextViewStyle {
    TextViewStyle::default().heading_font_size(|level, _| match level {
        1 => px(16.),
        2 => px(15.),
        3 => px(14.),
        4 => px(13.),
        _ => px(12.),
    })
}

#[derive(Default)]
struct ChannelBuffer {
    raw: String,
    published_len: usize,
}

impl ChannelBuffer {
    fn push(&mut self, s: &str) {
        self.raw.push_str(s);
    }

    fn publish(&mut self) -> bool {
        if self.published_len == self.raw.len() {
            return false;
        }
        self.published_len = self.raw.len();
        true
    }

    fn published(&self) -> &str {
        &self.raw[..self.published_len]
    }

    fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    fn take_raw(&mut self) -> String {
        self.published_len = 0;
        std::mem::take(&mut self.raw)
    }
}

pub struct StreamingBubbleView {
    body: ChannelBuffer,
    reasoning: ChannelBuffer,
    reasoning_expanded: bool,
    language: Language,
    last_publish: Option<Instant>,
    pending_publish: Option<Task<()>>,
    finished: bool,
    ingest_count: u64,
    publish_count: u64,
}

impl StreamingBubbleView {
    pub fn new(language: Language, _cx: &mut Context<Self>) -> Self {
        Self {
            body: ChannelBuffer::default(),
            reasoning: ChannelBuffer::default(),
            reasoning_expanded: false,
            language,
            last_publish: None,
            pending_publish: None,
            finished: false,
            ingest_count: 0,
            publish_count: 0,
        }
    }

    /// Append a streamed chunk into the appropriate raw channel and schedule at most one
    /// trailing flush timer within each 50ms window. First non-empty chunk publishes immediately.
    pub fn ingest(&mut self, chunk: &models::chat::ChatResponseChunk, cx: &mut Context<Self>) {
        if self.finished {
            return;
        }
        match chunk {
            models::chat::ChatResponseChunk::Content(text) => {
                if !text.is_empty() {
                    self.body.push(text);
                }
            }
            models::chat::ChatResponseChunk::Reasoning(text) => {
                if !text.is_empty() {
                    self.reasoning.push(text);
                }
            }
        }
        if self.body.is_empty() && self.reasoning.is_empty() {
            return;
        }
        self.ingest_count = self.ingest_count.saturating_add(1);

        let now = Instant::now();
        let should_publish_now = match self.last_publish {
            None => true,
            Some(last) => now.duration_since(last) >= PUBLISH_INTERVAL,
        };

        if should_publish_now {
            let changed = self.body.publish() | self.reasoning.publish();
            self.last_publish = Some(now);
            self.pending_publish = None;
            if changed {
                self.publish_count = self.publish_count.saturating_add(1);
                cx.notify();
            }
            return;
        }

        if self.pending_publish.is_some() {
            // Reuse the active timer without pushing its deadline forward.
            return;
        }

        let elapsed = self
            .last_publish
            .map(|last| now.duration_since(last))
            .unwrap_or(Duration::ZERO);
        let remaining = PUBLISH_INTERVAL.saturating_sub(elapsed);

        self.pending_publish = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(remaining).await;
            let _ = this.update(cx, |this, cx| {
                this.pending_publish = None;
                if this.finished {
                    return;
                }
                let changed = this.body.publish() | this.reasoning.publish();
                if changed {
                    this.last_publish = Some(Instant::now());
                    this.publish_count = this.publish_count.saturating_add(1);
                    cx.notify();
                }
            });
        }));
    }

    /// Finalize this stream, cancel any pending flush timer, and return the complete raw
    /// `(body, reasoning)` buffers without waiting for an extra render pass.
    pub fn take_final(&mut self) -> (String, String) {
        self.finished = true;
        self.pending_publish = None;
        log::debug!(
            "streaming_bubble finalize: ingests={} publishes={} body_len={} reasoning_len={}",
            self.ingest_count,
            self.publish_count,
            self.body.raw.len(),
            self.reasoning.raw.len()
        );
        (self.body.take_raw(), self.reasoning.take_raw())
    }
}

impl gpui::Render for StreamingBubbleView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let theme = cx.theme().clone();
        let bubble_color = theme.muted;

        let published_body = self.body.published();
        let published_reasoning = self.reasoning.published();
        let has_reasoning = !published_reasoning.is_empty();
        let has_body = !published_body.is_empty();

        v_flex().w_full().min_w_0().items_start().child(
            v_flex()
                .w_full()
                .min_w_0()
                .bg(bubble_color.opacity(0.15))
                .rounded_md()
                .px_2()
                .py_1()
                .gap_0p5()
                .when(has_reasoning, |this| {
                    let is_expanded = self.reasoning_expanded || !has_body;
                    this.child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .my_1()
                            .child(
                                h_flex()
                                    .id("reasoning-toggle-streaming")
                                    .cursor_pointer()
                                    .items_center()
                                    .gap_1()
                                    .on_mouse_down(
                                        gpui::MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.reasoning_expanded = !this.reasoning_expanded;
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        Icon::new(if is_expanded {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .size(px(12.0))
                                        .text_color(theme.muted_foreground),
                                    )
                                    .child(
                                        Label::new(if has_body {
                                            "已思考"
                                        } else {
                                            "思考中..."
                                        })
                                        .text_xs()
                                        .text_color(theme.muted_foreground),
                                    ),
                            )
                            .when(is_expanded, |this| {
                                this.child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .pl_2()
                                        .border_l_1()
                                        .border_color(theme.muted_foreground.opacity(0.3))
                                        .child(
                                            crate::ui::components::render_streaming_math_markdown(
                                                "reasoning",
                                                published_reasoning,
                                                CHAT_REASONING_FONT_SIZE,
                                                Some(theme.muted_foreground),
                                                Some(chat_reasoning_style()),
                                                window,
                                                cx,
                                            ),
                                        ),
                                )
                            }),
                    )
                })
                .child(if !has_body && !has_reasoning {
                    Label::new(i18n::t(I18nKey::AiThinking, self.language))
                        .text_size(CHAT_BODY_FONT_SIZE)
                        .text_color(theme.muted_foreground)
                        .into_any_element()
                } else if has_body {
                    crate::ui::components::render_streaming_math_markdown(
                        "body",
                        published_body,
                        CHAT_BODY_FONT_SIZE,
                        Some(theme.foreground),
                        Some(chat_body_style()),
                        window,
                        cx,
                    )
                } else {
                    div().into_any_element()
                })
                .when(!self.finished, |this| {
                    // Detached, non-selectable streaming indicator kept outside Markdown text.
                    this.child(
                        div()
                            .text_size(CHAT_BODY_FONT_SIZE)
                            .text_color(theme.foreground.opacity(0.65))
                            .child("▊"),
                    )
                }),
        )
    }
}
