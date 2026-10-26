use gpui::{App, SharedString, Window, div, prelude::*};
use gpui_component::{ActiveTheme, h_flex, v_flex};
use i18n::{I18nKey, Language, t};

pub(super) struct ListEntry {
    pub id: String,
    pub title: String,
    pub kind: I18nKey,
    pub differences: String,
    pub status: I18nKey,
}

pub(super) fn list_entry(
    entry: ListEntry,
    lang: Language,
    on_open: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let ListEntry {
        id,
        title,
        kind,
        differences,
        status,
    } = entry;
    let theme = cx.theme().clone();
    v_flex()
        .id(SharedString::from(id))
        .w_full()
        .p_4()
        .gap_2()
        .border_1()
        .border_color(theme.border)
        .rounded_lg()
        .cursor_pointer()
        .hover(|el| el.bg(theme.accent))
        .on_click(move |_, window, cx| on_open(window, cx))
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(if title.trim().is_empty() {
                    t(I18nKey::ReviewUntitled, lang).to_string()
                } else {
                    title
                }),
        )
        .child(
            h_flex()
                .gap_3()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(t(kind, lang))
                .child(t(status, lang)),
        )
        .child(div().text_sm().child(format!(
            "{}: {differences}",
            t(I18nKey::ReviewDifferences, lang)
        )))
}
