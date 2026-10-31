use super::*;
use crate::ui::dialogs::literature_review::{fields, list, review_frame};
use gpui::{AnyElement, SharedString, div};
use gpui_component::{
    ActiveTheme, Disableable,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use i18n::{Language, tf};
use std::collections::BTreeMap;

impl SyncReview {
    fn render_list(&self, lang: Language, cx: &mut Context<Self>) -> AnyElement {
        let mut groups: BTreeMap<GroupKey, Vec<&Item>> = BTreeMap::new();
        for item in &self.items {
            groups.entry(item.group.clone()).or_default().push(item);
        }
        let weak = cx.entity().downgrade();
        v_flex().id("sync-review-list").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.list_scroll).gap_3()
            .children(groups.into_iter().map(|(group, items)| {
                let mut labels = Vec::new();
                for item in &items {
                    if !matches!(&item.entry, Entry::Database(c) if c.conflict.entity_type == "literatures") {
                        labels.push(t(item.kind, lang).to_string());
                    }
                    labels.extend(
                        item.fields
                            .iter()
                            .filter(|field| field.different)
                            .map(|field| field.label.clone()),
                    );
                }
                labels.sort_unstable(); labels.dedup();
                let differences = if labels.is_empty() { t(I18nKey::DatabaseSyncVersionOnlyConflict, lang).to_string() } else { labels.join(" · ") };
                let pending = items.iter().any(|item| self.busy(&item.key));
                let failed = items.iter().any(|item| item.action_error.is_some() || item.problem.is_some());
                let weak = weak.clone();
                list::list_entry(list::ListEntry { id: group.id(), title: self.titles.get(&group).cloned().unwrap_or_default(),
                    kind: I18nKey::SyncConflicts, differences,
                    status: if pending { I18nKey::ReviewProcessing } else if failed { I18nKey::ReviewFailed } else { I18nKey::ReviewPending } }, lang,
                    move |_, cx| { let _ = weak.update(cx, |view, cx| {
                        view.selected_group = Some(group.clone());
                        view.selected_item = view.items.iter().find(|item| item.group == group).map(|item| item.key.clone());
                        view.detail_scroll = ScrollHandle::new(); cx.notify();
                    }); }, cx)
            })).into_any_element()
    }

    fn render_detail(
        &self,
        group: &GroupKey,
        item: &Item,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let can_select = self.can_select(item);
        let is_file = matches!(&item.entry, Entry::File(_));
        let weak = cx.entity().downgrade();
        let group_items: Vec<_> = self
            .items
            .iter()
            .filter(|item| &item.group == group)
            .collect();
        let mut body = v_flex()
            .id(SharedString::from(format!(
                "sync-review-detail-{}",
                item.key.id()
            )))
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(
                        Button::new("sync-review-back")
                            .ghost()
                            .icon(components::IconName::ChevronLeft)
                            .label(t(I18nKey::ReviewBack, lang))
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.selected_group = None;
                                view.selected_item = None;
                                cx.notify();
                            })),
                    )
                    .when(!is_file, |el| {
                        el.child(
                            Button::new("sync-review-filter")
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
                        )
                    }),
            )
            .child(
                div().font_weight(gpui::FontWeight::SEMIBOLD).child(
                    self.titles
                        .get(group)
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| t(I18nKey::ReviewUntitled, lang).to_string()),
                ),
            )
            .child(div().text_xs().text_color(theme.muted_foreground).child(tf(
                I18nKey::ReviewSyncItems,
                lang,
                &[&group_items.len().to_string()],
            )));
        if group_items.len() > 1 {
            body = body.child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .children(group_items.into_iter().map(|entry| {
                        let key = entry.key.clone();
                        Button::new(SharedString::from(format!("tab-{}", key.id())))
                            .label(format!(
                                "{} · {}",
                                t(entry.kind, lang),
                                entry.title.chars().take(60).collect::<String>()
                            ))
                            .when(entry.key == item.key, |button| button.primary())
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.selected_item = Some(key.clone());
                                view.detail_scroll = ScrollHandle::new();
                                cx.notify();
                            }))
                    })),
            );
        } else {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(t(item.kind, lang)),
            );
        }
        body =
            body.child(div().text_xs().text_color(theme.muted_foreground).child(t(
                if is_file {
                    I18nKey::ReviewWholeFile
                } else {
                    I18nKey::ReviewWholeRecord
                },
                lang,
            )))
            .when_some(item.problem, |el, key| {
                el.child(div().text_sm().text_color(theme.danger).child(t(key, lang)))
            })
            .when_some(item.action_error.clone(), |el, error| {
                el.child(div().text_sm().text_color(theme.danger).child(error))
            })
            .child(h_flex().gap_3().w_full().children(
                [false, true].into_iter().map(|remote| {
                    let key = item.key.clone();
                    Button::new(SharedString::from(format!("sync-review-source-{remote}")))
                        .flex_1()
                        .label(t(
                            if remote {
                                I18nKey::RemoteData
                            } else {
                                I18nKey::LocalData
                            },
                            lang,
                        ))
                        .when(item.choice == Some(remote), |button| button.primary())
                        .disabled(!can_select)
                        .on_click(
                            cx.listener(move |view, _, _, cx| view.select_source(&key, remote, cx)),
                        )
                }),
            ));
        let mut rows = v_flex()
            .id("sync-review-fields")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.detail_scroll)
            .gap_4()
            .when(
                !is_file
                    && item.problem.is_none()
                    && !item.fields.iter().any(|field| field.different),
                |el| {
                    el.child(
                        div()
                            .text_sm()
                            .child(t(I18nKey::DatabaseSyncVersionOnlyConflict, lang)),
                    )
                },
            )
            .children(
                item.fields
                    .iter()
                    .filter(|field| is_file || !self.only_differences || field.different)
                    .map(|field| {
                        let weak = weak.clone();
                        let key = item.key.clone();
                        fields::field_row(
                            field,
                            lang,
                            move |remote, _, cx| {
                                let _ = weak
                                    .update(cx, |view, cx| view.select_source(&key, remote, cx));
                            },
                            can_select,
                            cx,
                        )
                    }),
            );
        if let Entry::File(c) = &item.entry {
            rows = rows
                .child(
                    h_flex()
                        .gap_3()
                        .w_full()
                        .children([false, true].into_iter().map(|side| {
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_2()
                                .child(div().text_xs().text_color(theme.muted_foreground).child(
                                    if side {
                                        t(I18nKey::ReviewUnavailable, lang).to_string()
                                    } else {
                                        item.file_record
                                            .as_ref()
                                            .map(|a| {
                                                format!(
                                                    "{}: {} B",
                                                    t(I18nKey::ReviewRecordedFileSize, lang),
                                                    a.file_size
                                                )
                                            })
                                            .unwrap_or_else(|| {
                                                t(I18nKey::SyncLocalUnavailable, lang).to_string()
                                            })
                                    },
                                ))
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "sync-review-pdf-{side}"
                                    )))
                                    .label("PDF")
                                    .disabled(true),
                                )
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(t(I18nKey::ReviewFilePreviewNote, lang)),
                )
                .child(
                    div()
                        .text_sm()
                        .child(t(I18nKey::SyncPdfUpdateWarning, lang)),
                );
            let reason = if item.legacy() {
                I18nKey::SyncLegacyRecovery
            } else {
                match c.reason.as_str() {
                    "file_conflict" => I18nKey::SyncConflicts,
                    "unknown_divergence" => I18nKey::SyncUnknownDivergence,
                    "recovery_required" => I18nKey::SyncRecoveryRequired,
                    _ => I18nKey::FileSyncNeedsAttention,
                }
            };
            rows = rows.child(div().text_sm().child(t(reason, lang)));
        }
        let key = item.key.clone();
        rows = rows.child(
            Button::new("sync-review-technical")
                .ghost()
                .label(t(I18nKey::SyncDetails, lang))
                .on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(item) = view.items.iter_mut().find(|item| item.key == key) {
                        item.details = !item.details;
                    }
                    cx.notify();
                })),
        );
        if item.details {
            let mut details = Vec::new();
            match &item.entry {
                Entry::Database(c) => {
                    details.push(format!(
                        "{}: {}",
                        t(I18nKey::SyncFieldReference, lang),
                        c.conflict.entity_id
                    ));
                    details.push(format!(
                        "{}: {}",
                        t(I18nKey::SyncRemoteVersion, lang),
                        c.conflict.remote_version
                    ));
                }
                Entry::File(c) => {
                    details.push(format!(
                        "{}: {}",
                        t(I18nKey::SyncAttachmentLabel, lang),
                        c.attachment_id
                    ));
                    details.push(format!(
                        "{}: {}",
                        t(I18nKey::SyncRemoteTargetLabel, lang),
                        c.target_fingerprint
                    ));
                    details.push(format!(
                        "{}: {}",
                        t(I18nKey::SyncObjectPathLabel, lang),
                        c.object_key
                    ));
                    details.push(format!(
                        "{}: {}",
                        t(I18nKey::SyncRemoteVersion, lang),
                        c.remote_version
                    ));
                    details.push(format!(
                        "{}: {}",
                        t(I18nKey::ReviewRecordedHash, lang),
                        c.local_sha256
                    ));
                    if let Some(record) = &item.file_record {
                        details.push(format!(
                            "{}: {}",
                            t(I18nKey::SyncLocalPathLabel, lang),
                            record.file_path
                        ));
                    }
                }
            }
            if let GroupKey::Literature(id) = &item.group {
                details.push(format!("{}: {}", t(I18nKey::SyncLiteratureLabel, lang), id));
            }
            rows = rows.child(
                v_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .children(details.into_iter().map(|text| div().child(text))),
            );
        }
        let recovery_key = item.key.clone();
        let recheck_key = item.key.clone();
        let apply_key = item.key.clone();
        body.child(rows)
            .when(item.choice.is_none() && can_select, |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(t(I18nKey::ReviewSelectSource, lang)),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .justify_end()
                    .when(is_file, |el| {
                        el.child(
                            Button::new("sync-review-recovery")
                                .ghost()
                                .label(t(I18nKey::SyncRetainedFiles, lang))
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.reveal_recovery(&recovery_key, cx)
                                })),
                        )
                        .child(
                            Button::new("sync-review-recheck")
                                .ghost()
                                .label(t(I18nKey::CheckLocalFiles, lang))
                                .disabled(
                                    item.legacy() || self.busy(&item.key) || self.read_errors.files,
                                )
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.file_action(&recheck_key, FileAction::Recheck, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new("sync-review-apply")
                            .primary()
                            .label(t(
                                if self.busy(&item.key) {
                                    I18nKey::ReviewProcessing
                                } else {
                                    I18nKey::ReviewApply
                                },
                                lang,
                            ))
                            .disabled(!can_select || item.choice.is_none())
                            .on_click(
                                cx.listener(move |view, _, _, cx| view.apply(&apply_key, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for SyncReview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.app.current_language();
        let theme = cx.theme().clone();
        let content = match (
            self.selected_group.as_ref(),
            self.selected_item
                .as_ref()
                .and_then(|key| self.items.iter().find(|item| &item.key == key)),
        ) {
            (Some(group), Some(item)) => self.render_detail(group, item, lang, cx),
            _ => self.render_list(lang, cx),
        };
        let mut frame = v_flex().flex_1().min_h_0().gap_3().child(
            h_flex().justify_end().child(
                Button::new("sync-review-reload")
                    .ghost()
                    .label(t(I18nKey::ReviewReload, lang))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.notice = None;
                        view.reload();
                        if view.complete() {
                            window.close_dialog(cx);
                        } else {
                            cx.notify();
                        }
                    })),
            ),
        );
        for (failed, source) in [
            (self.read_errors.database, I18nKey::DatabaseSyncConflict),
            (self.read_errors.files, I18nKey::FileSyncNeedsAttention),
        ] {
            if failed {
                frame = frame.child(div().text_sm().text_color(theme.danger).child(format!(
                    "{}: {}",
                    t(source, lang),
                    t(I18nKey::SyncStateReadFailed, lang)
                )));
            }
        }
        if self.read_errors.references {
            frame = frame.child(
                div()
                    .text_sm()
                    .text_color(theme.danger)
                    .child(t(I18nKey::ReviewReferencesReadFailed, lang)),
            );
        }
        if let Some(notice) = &self.notice {
            frame = frame.child(
                div()
                    .text_sm()
                    .text_color(theme.danger)
                    .child(notice.clone()),
            );
        }
        review_frame(frame.child(content).into_any_element(), None, window)
    }
}
