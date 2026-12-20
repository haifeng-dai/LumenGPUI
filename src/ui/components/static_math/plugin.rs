use super::delimiters::NormalizedMarkdown;
use super::raster::RgbaKey;
use super::service::{FormulaLookup, ImageKey, LayoutKey, MathRenderService, RequestContext};
use gpui::{
    App, ClipboardItem, Hsla, IntoElement, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, Window, div, img, prelude::*, px,
};
use gpui_component::ActiveTheme;
use gpui_component::text::{
    InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
    markdown_ast,
};
use gpui_component::{Icon, IconName, h_flex, v_flex};
use latex::typeset::MathMode;
use std::sync::{Arc, RwLock};
use std::time::Duration;

pub const INLINE_PLUGIN_NAME: &str = "lumen-static-inline";
pub const BLOCK_PLUGIN_NAME: &str = "lumen-static-display";

/// Immutable snapshot shared with plugins so `parse()` can map AST spans back to the exact
/// original Markdown source without accessing GPUI entities.
pub struct SourceSnapshot {
    pub original: Arc<str>,
    pub normalized: Arc<NormalizedMarkdown>,
}

/// Snapshot source passed to plugins: static views hold an immutable snapshot directly while
/// streaming views share a replaceable handle updated only on prefix-compatible appends.
#[derive(Clone)]
pub enum SnapshotHandle {
    Static(Arc<SourceSnapshot>),
    Streaming(Arc<RwLock<Arc<SourceSnapshot>>>),
}

impl SnapshotHandle {
    fn load(&self) -> Arc<SourceSnapshot> {
        match self {
            Self::Static(snap) => Arc::clone(snap),
            Self::Streaming(slot) => {
                // Clone the Arc and drop the read lock immediately before any mapping work.
                let guard = slot.read().unwrap_or_else(|e| e.into_inner());
                Arc::clone(&*guard)
            }
        }
    }
}

/// Custom AST payload stored on math `MarkdownNode`s.
#[derive(Clone)]
struct ParsedMath {
    latex: Arc<str>,
    raw_source: SharedString,
}

/// Shared plugin type registered twice (inline and display) on `TextView`.
pub struct StaticMathPlugin {
    mode: MathMode,
    source_snapshot: SnapshotHandle,
    req_ctx: RequestContext,
    text_color: Hsla,
    block_font_size: Pixels,
    content_version: u64,
}

impl StaticMathPlugin {
    pub fn new(
        mode: MathMode,
        source_snapshot: SnapshotHandle,
        req_ctx: RequestContext,
        text_color: Hsla,
        block_font_size: Pixels,
        content_version: u64,
    ) -> Self {
        Self {
            mode,
            source_snapshot,
            req_ctx,
            text_color,
            block_font_size,
            content_version,
        }
    }

    fn global_norm_range(
        node: &markdown_ast::Node,
        ctx: &MarkdownParseContext<'_>,
    ) -> Option<std::ops::Range<usize>> {
        let pos = node.position()?;
        let base = ctx.offset();
        Some((base + pos.start.offset)..(base + pos.end.offset))
    }

    fn recover_raw_source(
        &self,
        snapshot: &SourceSnapshot,
        node: &markdown_ast::Node,
        ctx: &MarkdownParseContext<'_>,
    ) -> String {
        if let Some(norm_range) = Self::global_norm_range(node, ctx)
            && let Some(orig) = snapshot
                .normalized
                .original_slice(&snapshot.original, norm_range)
        {
            return orig.to_owned();
        }
        ctx.node_source(node).unwrap_or_default().to_owned()
    }
}

impl MarkdownPlugin for StaticMathPlugin {
    fn name(&self) -> &str {
        match self.mode {
            MathMode::Inline => INLINE_PLUGIN_NAME,
            MathMode::Display => BLOCK_PLUGIN_NAME,
        }
    }

    fn is_block(&self) -> bool {
        self.mode == MathMode::Display
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        ctx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let (value, node_mode) = match node {
            markdown_ast::Node::InlineMath(m) => (m.value.as_str(), MathMode::Inline),
            markdown_ast::Node::Math(m) => (m.value.as_str(), MathMode::Display),
            markdown_ast::Node::InlineCode(_) if self.mode == MathMode::Inline => {
                let snapshot = self.source_snapshot.load();
                let norm_range = Self::global_norm_range(node, ctx)?;
                let (orig_range, body_range) = snapshot.normalized.marker_at(norm_range)?;
                let raw = snapshot.original.get(orig_range)?;
                let body = snapshot.original.get(body_range)?;
                let raw_shared: SharedString = raw.to_owned().into();
                let data = ParsedMath {
                    latex: Arc::from(body.trim()),
                    raw_source: raw_shared.clone(),
                };
                return Some(
                    MarkdownNode::new(self.name(), data)
                        .text(raw_shared.clone())
                        .markdown(raw_shared),
                );
            }
            _ => return None,
        };
        if node_mode != self.mode {
            return None;
        }
        let snapshot = self.source_snapshot.load();
        let raw = self.recover_raw_source(&snapshot, node, ctx);
        let raw_shared: SharedString = raw.into();
        let data = ParsedMath {
            latex: Arc::from(value.trim()),
            raw_source: raw_shared.clone(),
        };
        Some(
            MarkdownNode::new(self.name(), data)
                .text(raw_shared.clone())
                .markdown(raw_shared),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        style: &InlineRenderContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let parsed = node.data::<ParsedMath>()?;
        let font_size = f32::from(style.font_size());
        let scale_factor = window.scale_factor();
        let color_key = RgbaKey::from(self.text_color);
        let key = ImageKey::new(
            LayoutKey::new(&parsed.latex, MathMode::Inline),
            font_size,
            scale_factor,
            color_key,
        );

        match MathRenderService::lookup_or_request(key, self.req_ctx.clone(), cx) {
            FormulaLookup::Ready(rendered) => {
                let m = rendered.metrics;
                Some(
                    InlineElement::new(img(rendered.image).w(px(m.width)).h(px(m.height)))
                        .with_baseline(px(m.baseline)),
                )
            }
            FormulaLookup::Pending | FormulaLookup::Failed => {
                let fallback = parsed.raw_source.clone();
                let color = self.text_color;
                Some(InlineElement::new(
                    div()
                        .text_size(style.font_size())
                        .text_color(color.opacity(0.75))
                        .child(fallback),
                ))
            }
        }
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(parsed) = node.data::<ParsedMath>() else {
            return div().child(node.as_text().to_owned()).into_any_element();
        };

        let font_size = f32::from(self.block_font_size);
        let scale_factor = window.scale_factor();
        let color_key = RgbaKey::from(self.text_color);
        let key = ImageKey::new(
            LayoutKey::new(&parsed.latex, MathMode::Display),
            font_size,
            scale_factor,
            color_key,
        );

        let node_start = node.source_range().map_or(0, |r| r.start);
        let feedback_key = format!(
            "static-math-{:?}-{}-{}",
            self.req_ctx.entity_id, self.content_version, node_start
        );
        let is_copied = cx
            .global::<crate::app_state::ui::UiState>()
            .copied_formula_id
            .as_deref()
            == Some(feedback_key.as_str());
        let theme_muted = cx.theme().muted;
        let theme_muted_fg = cx.theme().muted_foreground;
        let theme_success = cx.theme().green;

        let body_element = match MathRenderService::lookup_or_request(key, self.req_ctx.clone(), cx)
        {
            FormulaLookup::Ready(rendered) => {
                let m = rendered.metrics;
                div()
                    .id(SharedString::from(format!("sm-scroll-{feedback_key}")))
                    .w_full()
                    .max_w_full()
                    .overflow_x_scroll()
                    .child(
                        // Center short equations without pushing the left edge of
                        // a long equation outside the scrollable content.
                        div()
                            .w(px(m.width))
                            .min_w_full()
                            .flex_shrink_0()
                            .flex()
                            .justify_center()
                            .child(
                                img(rendered.image)
                                    .flex_shrink_0()
                                    .w(px(m.width))
                                    .h(px(m.height)),
                            ),
                    )
                    .into_any_element()
            }
            FormulaLookup::Pending | FormulaLookup::Failed => div()
                .id(SharedString::from(format!("sm-fallback-{feedback_key}")))
                .w_full()
                .max_w_full()
                .overflow_x_scroll()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(theme_muted.opacity(0.25))
                .text_size(self.block_font_size - px(2.0))
                .text_color(self.text_color.opacity(0.8))
                .child(parsed.raw_source.clone())
                .into_any_element(),
        };

        let bare_latex = parsed.latex.clone();
        let copy_btn = div()
            .id(SharedString::from(format!("sm-copy-{feedback_key}")))
            .flex_shrink_0()
            .cursor_pointer()
            .p_0p5()
            .rounded_sm()
            .hover(|s| s.bg(theme_muted.opacity(0.4)))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(bare_latex.to_string()));
                crate::app_state::ui::UiState::update(cx, |s| {
                    s.copied_formula_id = Some(feedback_key.clone());
                });
                cx.spawn({
                    let feedback_key = feedback_key.clone();
                    move |cx: &mut gpui::AsyncApp| {
                        let cx = cx.clone();
                        async move {
                            cx.background_executor()
                                .timer(Duration::from_millis(1500))
                                .await;
                            let _ = cx.update(|cx| {
                                crate::app_state::ui::UiState::update(cx, |s| {
                                    if s.copied_formula_id.as_deref() == Some(feedback_key.as_str())
                                    {
                                        s.copied_formula_id = None;
                                    }
                                });
                            });
                        }
                    }
                })
                .detach();
            })
            .child(
                Icon::new(if is_copied {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .size(gpui::rems(0.75))
                .text_color(if is_copied {
                    theme_success
                } else {
                    theme_muted_fg
                }),
            );

        v_flex()
            .w_full()
            .max_w_full()
            .py_1()
            .gap_0p5()
            .child(body_element)
            .child(h_flex().w_full().justify_end().child(copy_btn))
            .into_any_element()
    }
}
