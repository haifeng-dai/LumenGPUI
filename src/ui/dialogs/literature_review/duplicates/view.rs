use super::*;
use crate::ui::dialogs::literature_review::{fields, list, review_frame};
use gpui::{SharedString, div};
use gpui_component::{
    ActiveTheme, Disableable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex, v_flex,
};

impl DuplicateReview {
    fn render_list(&self, lang: Language, cx: &mut Context<Self>) -> gpui::AnyElement {
        let weak = cx.entity().downgrade();
        v_flex()
            .id("duplicate-review-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .gap_3()
            .when(self.groups.is_empty(), |el| {
                el.child(div().py_8().child(t(
                    if self.scanning {
                        I18nKey::ReviewProcessing
                    } else if self.no_duplicates_found {
                        I18nKey::NoDuplicatesFound
                    } else {
                        I18nKey::ReviewComplete
                    },
                    lang,
                )))
            })
            .children(self.groups.iter().map(|group| {
                let mut seen = HashSet::new();
                let mut labels = Vec::new();
                for other in &group.members[1..] {
                    for field in metadata::fields(&group.members[0], other, lang)
                        .into_iter()
                        .filter(|f| f.different)
                    {
                        if seen.insert(field.key) {
                            labels.push(t(field.label, lang));
                        }
                    }
                }
                if group.members.iter().any(|lit| !lit.attachments.is_empty()) {
                    labels.push(t(I18nKey::Attachment, lang));
                }
                let differences = if labels.is_empty() {
                    t(I18nKey::ReviewNoFieldDifferences, lang).to_string()
                } else {
                    labels.join(" · ")
                };
                let id = group.id.clone();
                let weak = weak.clone();
                list::list_entry(
                    list::ListEntry {
                        id: format!("duplicate-{id}"),
                        title: group.title.clone(),
                        kind: I18nKey::ReviewDuplicate,
                        differences,
                        status: if self.running.as_ref() == Some(&id) {
                            I18nKey::ReviewProcessing
                        } else if group.error.is_some() {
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
                            view.prepare_pair(&id, cx);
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
        group: &Group,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = cx.theme().clone();
        let editable = self.running.is_none() && group.error.is_none();
        let mut body =
            v_flex()
                .id("duplicate-review-detail")
                .flex_1()
                .min_h_0()
                .gap_3()
                .child(
                    h_flex()
                        .justify_between()
                        .gap_2()
                        .child(
                            Button::new("duplicate-back")
                                .ghost()
                                .label(t(I18nKey::ReviewBack, lang))
                                .on_click(cx.listener(|view, _, _, cx| {
                                    view.selected = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("duplicate-toggle-fields")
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
                    if group.title.is_empty() {
                        t(I18nKey::ReviewUntitled, lang).to_string()
                    } else {
                        group.title.clone()
                    },
                ))
                .child(div().text_xs().text_color(theme.muted_foreground).child(tf(
                    I18nKey::ReviewMembers,
                    lang,
                    &[&group.members.len().to_string()],
                )));
        if let Some(error) = group.error {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(theme.danger)
                    .child(failure_text(error, lang)),
            );
            if !error.may_have_changes {
                let id = group.id.clone();
                body = body.child(
                    Button::new("duplicate-reload")
                        .label(t(I18nKey::ReviewReload, lang))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if view.running.is_none() {
                                if let Some(group) = view.groups.iter_mut().find(|g| g.id == id) {
                                    group.pair = None;
                                }
                                view.prepare_pair(&id, cx);
                            }
                        })),
                );
            }
        }
        let Some(pair) = &group.pair else {
            return body.into_any_element();
        };
        let weak = cx.entity().downgrade();
        let mut rows = v_flex()
            .id("duplicate-review-fields")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.detail_scroll)
            .gap_4()
            .child(
                h_flex().w_full().gap_3().items_start().children(
                    [(false, &pair.left), (true, &pair.right)]
                        .into_iter()
                        .map(|(right, lit)| {
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_2()
                                .child(div().text_sm().child(t(
                                    if right {
                                        I18nKey::ReviewB
                                    } else {
                                        I18nKey::ReviewA
                                    },
                                    lang,
                                )))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(lit.id.clone()),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "duplicate-primary-{right}"
                                    )))
                                    .label(t(
                                        if pair.master_right == right {
                                            I18nKey::ReviewMaster
                                        } else {
                                            I18nKey::ReviewUseAsMaster
                                        },
                                        lang,
                                    ))
                                    .disabled(!editable || pair.master_right == right)
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.edit_pair(|pair| pair.master_right = right, cx)
                                    })),
                                )
                        }),
                ),
            )
            .when(!pair.fields.iter().any(|f| f.different), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(t(I18nKey::ReviewNoFieldDifferences, lang)),
                )
            })
            .children(
                pair.fields
                    .iter()
                    .filter(|f| !self.only_differences || f.different)
                    .map(|field| {
                        let weak = weak.clone();
                        let key = field.key.clone();
                        fields::field_row(
                            field,
                            lang,
                            move |right, _, cx| {
                                let _ = weak.update(cx, |view, cx| {
                                    view.edit_pair(
                                        |pair| {
                                            if let Some(field) =
                                                pair.fields.iter_mut().find(|f| f.key == key)
                                            {
                                                field.choice = Some(right);
                                            }
                                        },
                                        cx,
                                    )
                                });
                            },
                            editable,
                            cx,
                        )
                    }),
            );
        rows = rows.child(
            v_flex().gap_2().child(t(I18nKey::Attachment, lang)).child(
                h_flex().gap_3().w_full().items_start().children(
                    [&pair.left, &pair.right]
                        .into_iter()
                        .enumerate()
                        .map(|(side, lit)| {
                            let weak = weak.clone();
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_2()
                                .child(div().text_sm().child(t(
                                    if side == 0 {
                                        I18nKey::ReviewA
                                    } else {
                                        I18nKey::ReviewB
                                    },
                                    lang,
                                )))
                                .when(lit.attachments.is_empty(), |el| {
                                    el.child(t(I18nKey::ReviewEmpty, lang))
                                })
                                .children(lit.attachments.iter().filter(|a| !a.is_deleted).map(
                                    |att| {
                                        let weak = weak.clone();
                                        let id = att.id.clone();
                                        let main_window = self.main_window.clone();
                                        let literature = Arc::new(lit.clone());
                                        let preview_id = id.clone();
                                        v_flex()
                                            .gap_1()
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        Checkbox::new(SharedString::from(format!(
                                                            "duplicate-keep-{id}"
                                                        )))
                                                        .label(att.file_name.clone())
                                                        .checked(pair.keep.contains(&id))
                                                        .disabled(!editable)
                                                        .on_click(move |checked, _, cx| {
                                                            let _ = weak.update(cx, |view, cx| {
                                                                view.edit_pair(
                                                                    |pair| {
                                                                        if *checked {
                                                                            pair.keep.insert(
                                                                                id.clone(),
                                                                            );
                                                                        } else {
                                                                            pair.keep.remove(&id);
                                                                        }
                                                                    },
                                                                    cx,
                                                                )
                                                            });
                                                        }),
                                                    )
                                                    .when(is_pdf_attachment(att), |row| {
                                                        row.child(
                                                            Button::new(SharedString::from(
                                                                format!("duplicate-preview-{preview_id}"),
                                                            ))
                                                            .ghost()
                                                            .label(t(I18nKey::Preview, lang))
                                                            .disabled(!editable)
                                                            .on_click(move |_, _, cx| {
                                                                if let Some(main_window) =
                                                                    main_window.upgrade()
                                                                {
                                                                    main_window.update(cx, |main, cx| {
                                                                        main.open_pdf_preview_with_attachment(
                                                                            literature.clone(),
                                                                            preview_id.clone(),
                                                                            cx,
                                                                        );
                                                                    });
                                                                }
                                                            }),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground)
                                                    .child(format!(
                                                        "{} B{}",
                                                        att.file_size,
                                                        if att.is_main {
                                                            format!(
                                                                " · {}",
                                                                t(I18nKey::MainFile, lang)
                                                            )
                                                        } else {
                                                            String::new()
                                                        }
                                                    )),
                                            )
                                    },
                                ))
                        }),
                ),
            ),
        );
        if pair.confirming {
            let (master, source) = pair.master_and_source();
            let omitted = pair
                .left
                .attachments
                .iter()
                .chain(&pair.right.attachments)
                .filter(|a| !a.is_deleted && !pair.keep.contains(&a.id))
                .collect::<Vec<_>>();
            rows = rows.child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .border_1()
                    .border_color(theme.danger)
                    .rounded_md()
                    .child(t(I18nKey::ReviewMergeEffects, lang))
                    .child(format!(
                        "{}: {} ({})",
                        t(I18nKey::ReviewMaster, lang),
                        master.title,
                        master.id
                    ))
                    .child(format!(
                        "{}: {} ({})",
                        t(I18nKey::Trash, lang),
                        source.title,
                        source.id
                    ))
                    .child(t(
                        if omitted.is_empty() {
                            I18nKey::ReviewMergeKeepAll
                        } else {
                            I18nKey::ReviewMergeOmitted
                        },
                        lang,
                    ))
                    .children(
                        omitted
                            .into_iter()
                            .map(|a| div().text_sm().child(format!("{} ({})", a.file_name, a.id))),
                    )
                    .child(
                        Checkbox::new("duplicate-acknowledge")
                            .label(t(I18nKey::ReviewMergeAcknowledged, lang))
                            .checked(pair.acknowledged)
                            .disabled(!editable)
                            .on_click(cx.listener(|view, checked, _, cx| {
                                if view.running.is_none() {
                                    if let Some(group) = view
                                        .groups
                                        .iter_mut()
                                        .find(|g| Some(&g.id) == view.selected.as_ref())
                                        && let Some(pair) = &mut group.pair
                                    {
                                        pair.acknowledged = *checked;
                                    }
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
        body.child(rows)
            .child(
                h_flex().justify_end().gap_2().child(
                    Button::new("duplicate-submit")
                        .primary()
                        .label(t(
                            if self.running.as_ref() == Some(&group.id) {
                                I18nKey::ReviewProcessing
                            } else if pair.confirming {
                                I18nKey::ReviewConfirmMerge
                            } else {
                                I18nKey::ReviewMerge
                            },
                            lang,
                        ))
                        .disabled(!editable || (pair.confirming && !pair.acknowledged))
                        .on_click(cx.listener(|view, _, _, cx| {
                            let confirming = view
                                .groups
                                .iter()
                                .find(|g| Some(&g.id) == view.selected.as_ref())
                                .and_then(|g| g.pair.as_ref())
                                .is_some_and(|pair| pair.confirming);
                            if confirming {
                                view.merge(cx);
                            } else {
                                if let Some(group) = view
                                    .groups
                                    .iter_mut()
                                    .find(|g| Some(&g.id) == view.selected.as_ref())
                                    && let Some(pair) = &mut group.pair
                                {
                                    pair.confirming = true;
                                    pair.acknowledged = false;
                                    view.detail_scroll.scroll_to_bottom();
                                }
                                cx.notify();
                            }
                        })),
                ),
            )
            .into_any_element()
    }
}

fn is_pdf_attachment(attachment: &models::Attachment) -> bool {
    attachment
        .mime_type
        .as_deref()
        .is_some_and(|mime_type| mime_type.eq_ignore_ascii_case("application/pdf"))
        || attachment.file_name.to_ascii_lowercase().ends_with(".pdf")
        || attachment.file_path.to_ascii_lowercase().ends_with(".pdf")
}

impl Render for DuplicateReview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.app.current_language();
        let content = match self
            .groups
            .iter()
            .find(|g| Some(&g.id) == self.selected.as_ref())
        {
            Some(group) => self.render_detail(group, lang, cx),
            None => self.render_list(lang, cx),
        };
        review_frame(content, lang, window)
    }
}
