pub mod delimiters;
pub mod plugin;
pub mod raster;
pub mod service;

use delimiters::NormalizedMarkdown;
use gpui::{
    AnyElement, AppContext, Context, ElementId, Entity, Hsla, IntoElement, ParentElement, Pixels,
    SharedString, Styled, Window, div, px,
};
use gpui_component::ActiveTheme;
use gpui_component::text::{MarkdownExtensions, TextView, TextViewState, TextViewStyle};
use latex::typeset::MathMode;
use plugin::{SnapshotHandle, SourceSnapshot, StaticMathPlugin};
use service::{MathRenderService, RequestContext};
use std::sync::{Arc, RwLock};

struct StaticMathViewState {
    snapshot: Arc<SourceSnapshot>,
    content_version: u64,
    text_state: Entity<TextViewState>,
}

struct StreamingMathViewState {
    snapshot: Arc<SourceSnapshot>,
    snapshot_slot: Arc<RwLock<Arc<SourceSnapshot>>>,
    content_version: u64,
    parser_revision: u64,
    text_state: Entity<TextViewState>,
    compat_appends: u64,
    prefix_replaces: u64,
}

fn create_text_state<V: 'static>(
    initial_text: &str,
    content_version: u64,
    cx: &mut Context<V>,
) -> Entity<TextViewState> {
    let text_state = cx.new(|cx| {
        let tv_id = cx.entity_id();
        cx.on_release(move |_, cx| {
            MathRenderService::forget_view(tv_id, cx);
        })
        .detach();
        TextViewState::markdown(initial_text, cx)
    });
    MathRenderService::set_view_version(text_state.entity_id(), content_version, cx);
    text_state
}

fn assemble_text_view(
    text_state: &Entity<TextViewState>,
    snapshot_handle: SnapshotHandle,
    parser_revision: u64,
    content_version: u64,
    font_size: Pixels,
    text_color: Hsla,
    heading_style: Option<TextViewStyle>,
) -> AnyElement {
    let block_font_size = font_size + px(2.0);
    let req_ctx = RequestContext {
        entity_id: text_state.entity_id(),
        weak_state: text_state.downgrade(),
        content_version,
    };

    let inline_plugin = StaticMathPlugin::new(
        MathMode::Inline,
        snapshot_handle.clone(),
        req_ctx.clone(),
        text_color,
        block_font_size,
        content_version,
    );
    let display_plugin = StaticMathPlugin::new(
        MathMode::Display,
        snapshot_handle,
        req_ctx,
        text_color,
        block_font_size,
        content_version,
    );

    let extensions = MarkdownExtensions::default()
        .parser_revision(parser_revision)
        .plugin(inline_plugin)
        .plugin(display_plugin);

    let mut tv = TextView::new(text_state)
        .markdown_extensions(extensions)
        .selectable(true)
        .scrollable(false)
        .text_size(font_size)
        .text_color(text_color);

    if let Some(style) = heading_style {
        tv = tv.style(style);
    }

    div().w_full().min_w_0().child(tv).into_any_element()
}

/// Render static Markdown with native inline and display math powered by `latex::typeset`.
///
/// The caller owns outer layout, dimensions, and scrolling. `TextViewState` is cached per
/// `(host_entity_id, base_id)` using `window.use_keyed_state`, so unchanged content reuses the
/// parsed document while style/scale changes only re-request tinted formula rasters.
pub fn render_static_math_markdown<V: 'static>(
    base_id: impl Into<SharedString>,
    content: &str,
    font_size: Pixels,
    color: Option<Hsla>,
    heading_style: Option<TextViewStyle>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let base_id: SharedString = base_id.into();
    let host_id = cx.entity_id();
    let state_key = ElementId::Name(SharedString::from(format!(
        "static-math-view-{host_id:?}-{base_id}"
    )));

    let view_state: Entity<StaticMathViewState> = window.use_keyed_state(state_key, cx, |_, cx| {
        let content_version = 1u64;
        let normalized = Arc::new(NormalizedMarkdown::normalize(content, content_version));
        let original: Arc<str> = Arc::from(content);
        let text_state = create_text_state(&normalized.text, content_version, cx);
        StaticMathViewState {
            snapshot: Arc::new(SourceSnapshot {
                original,
                normalized,
            }),
            content_version,
            text_state,
        }
    });

    let (snapshot, content_version, text_state) = view_state.update(cx, |st, cx| {
        if st.snapshot.original.as_ref() != content {
            st.content_version = st.content_version.wrapping_add(1).max(1);
            let normalized = Arc::new(NormalizedMarkdown::normalize(content, st.content_version));
            let original: Arc<str> = Arc::from(content);
            st.snapshot = Arc::new(SourceSnapshot {
                original,
                normalized,
            });
            let next_text = st.snapshot.normalized.text.clone();
            let text_entity = st.text_state.clone();
            let version = st.content_version;
            text_entity.update(cx, |tv, cx| {
                tv.set_text(&next_text, cx);
            });
            MathRenderService::set_view_version(text_entity.entity_id(), version, cx);
        }
        (
            Arc::clone(&st.snapshot),
            st.content_version,
            st.text_state.clone(),
        )
    });

    let text_color = color.unwrap_or_else(|| cx.theme().foreground);
    assemble_text_view(
        &text_state,
        SnapshotHandle::Static(snapshot),
        content_version,
        content_version,
        font_size,
        text_color,
        heading_style,
    )
}

/// Render streaming Markdown with incremental `TextViewState` appends while keeping
/// `content_version` (resource/feedback tracking) separate from `parser_revision` (Markdown
/// extension config). Prefix-incompatible rewrites replace only this channel's `TextViewState`
/// and snapshot slot so in-flight parse tasks keep their valid prior mapping.
pub fn render_streaming_math_markdown<V: 'static>(
    base_id: impl Into<SharedString>,
    content: &str,
    font_size: Pixels,
    color: Option<Hsla>,
    heading_style: Option<TextViewStyle>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let base_id: SharedString = base_id.into();
    let host_id = cx.entity_id();
    let state_key = ElementId::Name(SharedString::from(format!(
        "streaming-math-view-{host_id:?}-{base_id}"
    )));

    let view_state: Entity<StreamingMathViewState> =
        window.use_keyed_state(state_key, cx, |_, cx| {
            let content_version = 1u64;
            let parser_revision = 1u64;
            let normalized = Arc::new(NormalizedMarkdown::streaming(content, content_version));
            let original: Arc<str> = Arc::from(content);
            let snapshot = Arc::new(SourceSnapshot {
                original,
                normalized,
            });
            let snapshot_slot = Arc::new(RwLock::new(Arc::clone(&snapshot)));
            let text_state = create_text_state(&snapshot.normalized.text, content_version, cx);
            StreamingMathViewState {
                snapshot,
                snapshot_slot,
                content_version,
                parser_revision,
                text_state,
                compat_appends: 0,
                prefix_replaces: 0,
            }
        });

    let (snapshot_slot, parser_revision, content_version, text_state) =
        view_state.update(cx, |st, cx| {
            if st.snapshot.original.as_ref() != content {
                let next_version = st.content_version.wrapping_add(1).max(1);
                let next_norm = Arc::new(NormalizedMarkdown::streaming(content, next_version));
                let next_orig: Arc<str> = Arc::from(content);
                let next_snapshot = Arc::new(SourceSnapshot {
                    original: next_orig,
                    normalized: next_norm,
                });

                let compatible = st.snapshot.normalized.is_compatible_append(
                    &st.snapshot.original,
                    content,
                    &next_snapshot.normalized,
                );

                st.content_version = next_version;
                st.snapshot = Arc::clone(&next_snapshot);

                if compatible {
                    // Publish new snapshot first (keeping parser_revision fixed), register the
                    // updated content version, then issue a single `set_text` so gpui-base uses
                    // its incremental `push_str` path.
                    {
                        let mut guard = st.snapshot_slot.write().unwrap_or_else(|e| e.into_inner());
                        *guard = Arc::clone(&next_snapshot);
                    }
                    let text_entity = st.text_state.clone();
                    MathRenderService::set_view_version(text_entity.entity_id(), next_version, cx);
                    let next_text = next_snapshot.normalized.text.clone();
                    text_entity.update(cx, |tv, cx| {
                        tv.set_text(&next_text, cx);
                    });
                    st.compat_appends = st.compat_appends.saturating_add(1);
                } else {
                    // Prefix rewrite or mapping change: allocate a fresh snapshot slot and
                    // `TextViewState` so old parse tasks keep their immutable prior slot.
                    st.snapshot_slot = Arc::new(RwLock::new(Arc::clone(&next_snapshot)));
                    st.text_state =
                        create_text_state(&next_snapshot.normalized.text, next_version, cx);
                    st.prefix_replaces = st.prefix_replaces.saturating_add(1);
                    log::debug!(
                        "static_math streaming: prefix replace #{} (compat_appends={})",
                        st.prefix_replaces,
                        st.compat_appends
                    );
                }
            }
            (
                Arc::clone(&st.snapshot_slot),
                st.parser_revision,
                st.content_version,
                st.text_state.clone(),
            )
        });

    let text_color = color.unwrap_or_else(|| cx.theme().foreground);
    assemble_text_view(
        &text_state,
        SnapshotHandle::Streaming(snapshot_slot),
        parser_revision,
        content_version,
        font_size,
        text_color,
        heading_style,
    )
}
