use gpui::{App, SharedString, Window, div, prelude::*};
use gpui_component::{ActiveTheme, h_flex, v_flex};
use i18n::{I18nKey, Language, t};
use std::rc::Rc;

/// Presentation state only. The caller owns the operation and its confirmation rules.
pub(super) struct ComparisonField {
    pub key: String,
    pub label: I18nKey,
    pub left: String,
    pub right: String,
    pub different: bool,
    pub choice: Option<bool>,
}

pub(super) fn field_row(
    field: &ComparisonField,
    lang: Language,
    on_select: impl Fn(bool, &mut Window, &mut App) + 'static,
    enabled: bool,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let on_select = Rc::new(on_select);
    v_flex()
        .gap_2()
        .w_full()
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(t(field.label, lang)),
        )
        .child(
            h_flex().w_full().items_stretch().gap_3().children(
                [(false, &field.left), (true, &field.right)]
                    .into_iter()
                    .map(|(right, value)| {
                        let on_select = on_select.clone();
                        let selected = field.different && field.choice == Some(right);
                        div()
                            .id(SharedString::from(format!("review-{}-{right}", field.key)))
                            .flex_1()
                            .min_w_0()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(if selected {
                                theme.primary
                            } else {
                                theme.border
                            })
                            .when(selected, |el| el.bg(theme.accent))
                            .when(field.different && enabled, |el| {
                                el.cursor_pointer()
                                    .on_click(move |_, window, cx| on_select(right, window, cx))
                            })
                            .child(
                                h_flex()
                                    .items_start()
                                    .gap_2()
                                    .child(div().text_color(theme.primary).child(if selected {
                                        "●"
                                    } else if field.different {
                                        "○"
                                    } else {
                                        ""
                                    }))
                                    .child(div().flex_1().min_w_0().text_sm().child(
                                        if value.is_empty() {
                                            t(I18nKey::ReviewEmpty, lang).to_string()
                                        } else {
                                            value.clone()
                                        },
                                    )),
                            )
                    }),
            ),
        )
}
