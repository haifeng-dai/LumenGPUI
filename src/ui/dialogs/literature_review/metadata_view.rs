use super::fields::ComparisonField;
use super::{fields, list, metadata, open_review_dialog, review_frame};
use gpui::{App, ScrollHandle, SharedString, Window, div, prelude::*};
use gpui_component::{
    ActiveTheme, Disableable,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{I18nKey, Language, t};
use models::Literature;
use services::app::MainApp;
use std::sync::Arc;

struct MetadataItem {
    left: Arc<Literature>,
    right: Literature,
    fields: Vec<ComparisonField>,
    error: Option<String>,
}

/// A session owns presentation and selections, not a new synchronization workflow.
struct MetadataReview {
    app: Arc<MainApp>,
    items: Vec<MetadataItem>,
    selected: Option<String>,
    only_differences: bool,
    list_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
}

pub(crate) fn open_metadata_review(
    app: Arc<MainApp>,
    pairs: Vec<(Arc<Literature>, Literature)>,
    window: &mut Window,
    cx: &mut App,
) {
    if pairs.is_empty() {
        return;
    }
    let lang = app.current_language();
    let items: Vec<_> = pairs
        .into_iter()
        .map(|(left, right)| {
            let fields = metadata::fields(&left, &right, lang);
            MetadataItem {
                left,
                right,
                fields,
                error: None,
            }
        })
        .filter(|item| item.fields.iter().any(|field| field.different))
        .collect();
    if items.is_empty() {
        crate::ui::notification::show_notification(
            gpui_component::notification::NotificationType::Info,
            t(I18nKey::DataConsistentMsg, lang),
            cx,
        );
        return;
    }
    let view = cx.new(|_| MetadataReview {
        app,
        items,
        selected: None,
        only_differences: true,
        list_scroll: ScrollHandle::new(),
        detail_scroll: ScrollHandle::new(),
    });
    open_review_dialog(view, lang, window, cx);
}

impl MetadataReview {
    fn remove_current(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.take() {
            self.items.retain(|item| item.left.id != id);
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self
            .items
            .iter_mut()
            .find(|item| Some(&item.left.id) == self.selected.as_ref())
        else {
            return;
        };
        let merged = metadata::apply(&item.left, &item.right, &item.fields);
        match self.app.update_literature(merged) {
            Ok(()) => self.remove_current(cx),
            Err(error) => {
                log::error!("Metadata review save failed: {error:#}");
                item.error =
                    Some(t(I18nKey::ReviewSaveFailed, self.app.current_language()).to_string());
                cx.notify();
            }
        }
    }

    fn render_list(&self, lang: Language, cx: &mut Context<Self>) -> gpui::AnyElement {
        let weak = cx.entity().downgrade();
        v_flex()
            .id("literature-review-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .gap_3()
            .when(self.items.is_empty(), |el| {
                el.child(div().py_8().child(t(I18nKey::ReviewComplete, lang)))
            })
            .children(self.items.iter().map(|item| {
                let id = item.left.id.clone();
                let weak = weak.clone();
                let differences = item
                    .fields
                    .iter()
                    .filter(|field| field.different)
                    .map(|field| t(field.label, lang))
                    .collect::<Vec<_>>()
                    .join(" · ");
                list::list_entry(
                    list::ListEntry {
                        id: format!("metadata-{id}"),
                        title: item.left.title.clone(),
                        kind: I18nKey::ReviewMetadata,
                        differences,
                        status: if item.error.is_some() {
                            I18nKey::ReviewFailed
                        } else {
                            I18nKey::ReviewPending
                        },
                    },
                    lang,
                    move |_, cx| {
                        let _ = weak.update(cx, |view, cx| {
                            view.selected = Some(id.clone());
                            view.detail_scroll = ScrollHandle::new();
                            cx.notify();
                        });
                    },
                    cx,
                )
            }))
            .into_any_element()
    }

    fn render_detail(
        &self,
        item: &MetadataItem,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let weak = cx.entity().downgrade();
        let theme = cx.theme().clone();
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(
                        Button::new("review-back")
                            .ghost()
                            .label(t(I18nKey::ReviewBack, lang))
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.selected = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("review-toggle-fields")
                            .ghost()
                            .label(t(
                                if self.only_differences {
                                    I18nKey::ShowAll
                                } else {
                                    I18nKey::ReviewOnlyDifferences
                                },
                                lang,
                            ))
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.only_differences = !view.only_differences;
                                cx.notify();
                            })),
                    ),
            )
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(
                if item.left.title.is_empty() {
                    t(I18nKey::ReviewUntitled, lang).to_string()
                } else {
                    item.left.title.clone()
                },
            ))
            .when_some(item.error.clone(), |el, error| {
                el.child(div().text_sm().text_color(theme.danger).child(error))
            })
            .child(
                h_flex()
                    .gap_3()
                    .w_full()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(div().flex_1().child(t(I18nKey::LocalData, lang)))
                    .child(div().flex_1().child(t(I18nKey::ReviewFetched, lang))),
            )
            .child(
                v_flex()
                    .id("literature-review-fields")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.detail_scroll)
                    .gap_4()
                    .children(
                        item.fields
                            .iter()
                            .filter(|field| !self.only_differences || field.different)
                            .map(|field| {
                                let weak = weak.clone();
                                let id = item.left.id.clone();
                                let key = field.key.clone();
                                fields::field_row(
                                    field,
                                    lang,
                                    move |right, _, cx| {
                                        let _ = weak.update(cx, |view, cx| {
                                            if let Some(item) = view
                                                .items
                                                .iter_mut()
                                                .find(|item| item.left.id == id)
                                                && let Some(field) = item
                                                    .fields
                                                    .iter_mut()
                                                    .find(|field| field.key == key)
                                            {
                                                field.choice = Some(right);
                                            }
                                            cx.notify();
                                        });
                                    },
                                    true,
                                    cx,
                                )
                            }),
                    )
                    .when(
                        !item.left.attachments.is_empty() || !item.right.attachments.is_empty(),
                        |el| {
                            el.child(
                                v_flex()
                                    .gap_2()
                                    .child(t(I18nKey::Attachment, lang))
                                    .child(h_flex().gap_3().items_start().children(
                                        [&*item.left, &item.right].into_iter().enumerate().map(
                                            |(side, lit)| {
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_2()
                                                    .children(lit.attachments.iter().map(
                                                        |attachment| {
                                                            div()
                                                                .text_sm()
                                                                .child(attachment.file_name.clone())
                                                        },
                                                    ))
                                                    .child(
                                                        Button::new(SharedString::from(format!(
                                                            "review-pdf-{side}"
                                                        )))
                                                        .label("PDF")
                                                        .disabled(true),
                                                    )
                                            },
                                        ),
                                    ))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(t(I18nKey::ReviewPreviewUnavailable, lang)),
                                    ),
                            )
                        },
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("review-skip")
                            .ghost()
                            .label(t(I18nKey::ReviewSkip, lang))
                            .on_click(cx.listener(|view, _, _, cx| view.remove_current(cx))),
                    )
                    .child(
                        Button::new("review-save")
                            .primary()
                            .label(t(I18nKey::Save, lang))
                            .disabled(
                                !item
                                    .fields
                                    .iter()
                                    .any(|field| field.different && field.choice == Some(true)),
                            )
                            .on_click(cx.listener(|view, _, _, cx| view.save(cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for MetadataReview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.app.current_language();
        let content = match self
            .items
            .iter()
            .find(|item| Some(&item.left.id) == self.selected.as_ref())
        {
            Some(item) => self.render_detail(item, lang, cx),
            None => self.render_list(lang, cx),
        };
        review_frame(content, lang, window)
    }
}
