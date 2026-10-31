use super::fields::ComparisonField;
use super::{
    attachment_badge, fields, is_pdf_attachment, list, metadata, open_review_dialog, review_frame,
};
use crate::ui::views::main_window::MainWindow;
use gpui::{App, ScrollHandle, SharedString, WeakEntity, Window, div, prelude::*};
use gpui_component::{
    ActiveTheme, Disableable, WindowExt,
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
    main_window: WeakEntity<MainWindow>,
    items: Vec<MetadataItem>,
    selected: Option<String>,
    only_differences: bool,
    list_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
}

pub(crate) fn open_metadata_review(
    app: Arc<MainApp>,
    main_window: WeakEntity<MainWindow>,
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
        main_window,
        items,
        selected: None,
        only_differences: true,
        list_scroll: ScrollHandle::new(),
        detail_scroll: ScrollHandle::new(),
    });
    open_review_dialog(view, lang, window, cx);
}

impl MetadataReview {
    fn remove_current(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(id) = self.selected.take() {
            self.items.retain(|item| item.left.id != id);
        }
        cx.notify();
        self.items.is_empty()
    }

    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(item) = self
            .items
            .iter_mut()
            .find(|item| Some(&item.left.id) == self.selected.as_ref())
        else {
            return false;
        };
        let merged = metadata::apply(&item.left, &item.right, &item.fields);
        match self.app.update_literature(merged) {
            Ok(()) => self.remove_current(cx),
            Err(error) => {
                log::error!("Metadata review save failed: {error:#}");
                item.error =
                    Some(t(I18nKey::ReviewSaveFailed, self.app.current_language()).to_string());
                cx.notify();
                false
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
            .children(self.items.iter().map(|item| {
                let id = item.left.id.clone();
                let weak = weak.clone();
                let differences = item
                    .fields
                    .iter()
                    .filter(|field| field.different)
                    .map(|field| field.label.clone())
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
                            .icon(components::IconName::ChevronLeft)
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
                                                let labels = models::Attachment::compute_labels(&lit.attachments);
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_2()
                                                    .child(
                                                        h_flex().flex_wrap().gap_2().children(lit.attachments
                                                            .iter()
                                                            .filter(|attachment| !attachment.is_deleted)
                                                            .map(|attachment| {
                                                                let local_attachment = item.left.attachments.iter().find(|local| {
                                                                    !local.is_deleted && local.id == attachment.id
                                                                });
                                                                let can_preview = local_attachment.is_some_and(is_pdf_attachment);
                                                                let main_window = self.main_window.clone();
                                                                let literature = item.left.clone();
                                                                let attachment_id = attachment.id.clone();
                                                                let label = labels.get(&attachment_id).cloned().unwrap_or_else(|| "FILE".into());
                                                                attachment_badge(label, &theme)
                                                                    .id(SharedString::from(format!("review-pdf-{side}-{attachment_id}")))
                                                                    .when(can_preview, |badge| {
                                                                        badge.cursor_pointer().on_click(move |_, _, cx| {
                                                                            if let Some(main_window) = main_window.upgrade() {
                                                                                main_window.update(cx, |main, cx| {
                                                                                    main.open_pdf_preview_with_attachment(
                                                                                        literature.clone(),
                                                                                        attachment_id.clone(),
                                                                                        cx,
                                                                                    );
                                                                                });
                                                                            }
                                                                        })
                                                                    })
                                                            })),
                                                    )
                                            },
                                        ),
                                    ))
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
                            .on_click(cx.listener(|view, _, window, cx| {
                                if view.remove_current(cx) {
                                    window.close_dialog(cx);
                                }
                            })),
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
                            .on_click(cx.listener(|view, _, window, cx| {
                                if view.save(cx) {
                                    window.close_dialog(cx);
                                }
                            })),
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
        review_frame(content, None, window)
    }
}
