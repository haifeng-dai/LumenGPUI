mod duplicates;
mod fields;
mod list;
mod metadata;
mod metadata_view;
mod sync_review;

pub(crate) use duplicates::open_duplicate_review;
pub(crate) use metadata_view::open_metadata_review;
pub(crate) use sync_review::open_sync_review;

use gpui::{App, Entity, Render, Window, div, prelude::*, px};
use gpui_component::{
    WindowExt,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, Language, t};

fn open_review_dialog<V: Render + 'static>(
    view: Entity<V>,
    lang: Language,
    window: &mut Window,
    cx: &mut App,
) {
    let width = px(1100.).min((window.viewport_size().width - px(32.)).max(px(0.)));
    window.open_dialog(cx, move |dialog, _, _| {
        let view = view.clone();
        dialog
            .w(width)
            .margin_top(px(16.))
            .title(t(I18nKey::ReviewTitle, lang))
            .overlay_closable(false)
            .on_ok(|_, _, _| false)
            .footer(div().hidden())
            .content(move |content, _, _| content.child(view.clone()))
    });
}

fn review_frame(content: gpui::AnyElement, lang: Language, window: &Window) -> impl IntoElement {
    let height = px(620.).min((window.viewport_size().height - px(160.)).max(px(0.)));
    v_flex().w_full().h(height).gap_3().child(content).child(
        h_flex().justify_end().child(
            Button::new("review-close")
                .ghost()
                .label(t(I18nKey::Close, lang))
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(gpui_component::dialog::Cancel), cx)
                }),
        ),
    )
}
