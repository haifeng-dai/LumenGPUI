mod view;

use super::{
    attachment_badge, fields::ComparisonField, is_pdf_attachment, metadata, open_review_dialog,
};
use crate::ui::views::main_window::MainWindow;
use gpui::{AnyWindowHandle, App, ScrollHandle, WeakEntity, Window, prelude::*};
use gpui_component::WindowExt;
use i18n::{I18nKey, Language, t, tf};
use models::Literature;
use services::app::{LiteratureMergeFailure, LiteratureMergeStage, MainApp};
use std::{collections::HashSet, sync::Arc};

struct Pair {
    left: Literature,
    right: Literature,
    fields: Vec<ComparisonField>,
    master_right: bool,
    keep: HashSet<String>,
}

impl Pair {
    fn new(left: Literature, right: Literature, lang: Language) -> Self {
        let mut fields = metadata::fields(&left, &right, lang);
        for field in &mut fields {
            if field.different && field.left.trim().is_empty() != field.right.trim().is_empty() {
                field.choice = Some(field.left.trim().is_empty());
            }
        }
        let mut has_main = false;
        let keep = left
            .attachments
            .iter()
            .chain(&right.attachments)
            .filter(|a| {
                if a.is_deleted {
                    false
                } else if a.is_main {
                    !std::mem::replace(&mut has_main, true)
                } else {
                    true
                }
            })
            .map(|a| a.id.clone())
            .collect();
        Self {
            left,
            right,
            fields,
            master_right: false,
            keep,
        }
    }

    fn master_and_source(&self) -> (&Literature, &Literature) {
        if self.master_right {
            (&self.right, &self.left)
        } else {
            (&self.left, &self.right)
        }
    }

    fn select_attachment(&mut self, id: &str, is_main: bool, checked: bool) {
        if is_main && checked {
            for attachment in self.left.attachments.iter().chain(&self.right.attachments) {
                if attachment.is_main {
                    self.keep.remove(&attachment.id);
                }
            }
        }
        if checked {
            self.keep.insert(id.to_owned());
        } else {
            self.keep.remove(id);
        }
    }
}

struct Group {
    id: String,
    title: String,
    members: Vec<Literature>,
    pair: Option<Pair>,
    error: Option<LiteratureMergeFailure>,
}

impl Group {
    fn advance(&mut self, merged: Literature, source_id: &str) {
        self.members
            .retain(|lit| lit.id != merged.id && lit.id != source_id);
        self.members.insert(0, merged);
        self.pair = None;
        self.error = None;
    }

    fn blocked(&self) -> bool {
        self.error.is_some_and(|e| e.may_have_changes)
    }
}

struct DuplicateReview {
    app: Arc<MainApp>,
    main_window: WeakEntity<MainWindow>,
    window_handle: AnyWindowHandle,
    groups: Vec<Group>,
    scanning: bool,
    no_duplicates_found: bool,
    selected: Option<String>,
    running: Option<String>,
    only_differences: bool,
    list_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
}

pub(crate) fn open_duplicate_review(
    app: Arc<MainApp>,
    main_window: WeakEntity<MainWindow>,
    window: &mut Window,
    cx: &mut App,
) {
    let lang = app.current_language();
    let window_handle = window.window_handle();
    let view = cx.new(|_| DuplicateReview {
        app,
        main_window,
        window_handle,
        groups: Vec::new(),
        scanning: true,
        no_duplicates_found: false,
        selected: None,
        running: None,
        only_differences: true,
        list_scroll: ScrollHandle::new(),
        detail_scroll: ScrollHandle::new(),
    });
    open_review_dialog(view.clone(), lang, window, cx);
    view.update(cx, |view, cx| view.start_scan(cx));
}

impl DuplicateReview {
    fn start_scan(&mut self, cx: &mut Context<Self>) {
        let app = self.app.clone();
        cx.spawn(async move |view, cx| {
            let groups = crate::RUNTIME
                .spawn_blocking(move || app.find_duplicates())
                .await
                .unwrap_or_else(|error| {
                    log::error!("Duplicate scan task failed: {error}");
                    Vec::new()
                });
            let _ = view.update(cx, |view, cx| {
                view.no_duplicates_found = groups.is_empty();
                view.groups = duplicate_groups(groups);
                view.scanning = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn prepare_pair(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(group) = self.groups.iter_mut().find(|g| g.id == id) else {
            return;
        };
        if group.blocked() {
            return;
        }
        if group.pair.is_none() && group.members.len() >= 2 {
            let result = self
                .app
                .literature_for_review(&group.members[0].id)
                .and_then(|left| {
                    self.app
                        .literature_for_review(&group.members[1].id)
                        .map(|right| (left, right))
                });
            match result {
                Ok((left, right)) => {
                    group.pair = Some(Pair::new(left, right, self.app.current_language()));
                    group.error = None;
                }
                Err(error) => {
                    log::error!("Could not load duplicate pair: {error:#}");
                    group.error = Some(LiteratureMergeFailure {
                        stage: LiteratureMergeStage::Check,
                        may_have_changes: false,
                    });
                }
            }
        }
        cx.notify();
    }

    fn merge(&mut self, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let Some(group) = self
            .groups
            .iter_mut()
            .find(|g| Some(&g.id) == self.selected.as_ref())
        else {
            return;
        };
        if group.blocked() || group.error.is_some() {
            return;
        }
        let Some(pair) = group.pair.as_mut() else {
            return;
        };
        let (master, source) = pair.master_and_source();
        let merged = metadata::apply_to(master, &pair.left, &pair.right, &pair.fields);
        let (master, source, keep) = (master.clone(), source.clone(), pair.keep.clone());
        let id = group.id.clone();
        self.running = Some(id.clone());
        let app = self.app.clone();
        let lang = app.current_language();
        let window_handle = self.window_handle;
        cx.notify();
        cx.spawn(async move |view, cx| {
            // Domain work completes independently of whether this view stays open.
            let source_id = source.id.clone();
            let source_title = source.title.clone();
            let result = crate::RUNTIME
                .spawn_blocking(move || {
                    app.merge_duplicate_literature(&master, &source, merged, &keep)
                })
                .await
                .unwrap_or_else(|error| {
                    log::error!("Duplicate merge task interrupted: {error}");
                    Err(LiteratureMergeFailure {
                        stage: LiteratureMergeStage::Interrupted,
                        may_have_changes: true,
                    })
                });
            let message = match &result {
                Ok(_) => (
                    gpui_component::notification::NotificationType::Success,
                    tf(I18nKey::LiteratureMergedMsg, lang, &[&source_title]),
                ),
                Err(error) => (
                    gpui_component::notification::NotificationType::Error,
                    failure_text(*error, lang),
                ),
            };
            let succeeded = result.is_ok();
            let should_close = view
                .update(cx, |view, cx| {
                    view.running = None;
                    if let Some(group) = view.groups.iter_mut().find(|g| g.id == id) {
                        match result {
                            Ok(merged) => group.advance(merged, &source_id),
                            Err(error) => group.error = Some(error),
                        }
                    }
                    view.groups.retain(|g| g.members.len() >= 2);
                    if !view
                        .groups
                        .iter()
                        .any(|g| Some(&g.id) == view.selected.as_ref())
                    {
                        view.selected = None;
                    }
                    if let Some(id) = view.selected.clone() {
                        view.prepare_pair(&id, cx);
                    }
                    cx.notify();
                    succeeded && view.groups.is_empty() && !view.no_duplicates_found
                })
                .unwrap_or(false);
            cx.update(|cx| {
                if should_close {
                    let _ = window_handle.update(cx, |_, window, cx| window.close_dialog(cx));
                }
                crate::ui::notification::show_notification(message.0, message.1, cx);
            });
        })
        .detach();
    }

    fn edit_pair(&mut self, edit: impl FnOnce(&mut Pair), cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        if let Some(group) = self
            .groups
            .iter_mut()
            .find(|g| Some(&g.id) == self.selected.as_ref())
            && !group.blocked()
            && group.error.is_none()
            && let Some(pair) = &mut group.pair
        {
            edit(pair);
            cx.notify();
        }
    }
}

fn duplicate_groups(groups: Vec<Vec<Literature>>) -> Vec<Group> {
    groups
        .into_iter()
        .filter(|members| members.len() >= 2)
        .map(|mut members| {
            members.sort_by(|a, b| {
                b.attachments
                    .len()
                    .cmp(&a.attachments.len())
                    .then_with(|| a.id.cmp(&b.id))
            });
            Group {
                id: members[0].id.clone(),
                title: members[0].title.clone(),
                members,
                pair: None,
                error: None,
            }
        })
        .collect()
}

fn failure_text(error: LiteratureMergeFailure, lang: Language) -> String {
    if error.stage == LiteratureMergeStage::Busy {
        return t(I18nKey::ReviewMergeBusy, lang).to_string();
    }
    if !error.may_have_changes {
        return t(I18nKey::ReviewMergeChanged, lang).to_string();
    }
    let stage = match error.stage {
        LiteratureMergeStage::Check | LiteratureMergeStage::Reload => I18nKey::ReviewReload,
        LiteratureMergeStage::Attachments => I18nKey::Attachment,
        LiteratureMergeStage::Metadata => I18nKey::Save,
        LiteratureMergeStage::Relations => I18nKey::ReviewRelations,
        LiteratureMergeStage::RetireSource => I18nKey::Trash,
        LiteratureMergeStage::Interrupted | LiteratureMergeStage::Busy => I18nKey::ReviewProcessing,
    };
    format!(
        "{} {}\n{}",
        t(I18nKey::ReviewMergeFailure, lang),
        t(stage, lang),
        t(I18nKey::ReviewMergePartial, lang)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{
        LiteratureType,
        constructors::{create_attachment, create_literature},
    };

    #[test]
    fn main_files_are_mutually_exclusive_and_attachments_remain_independent() {
        let mut left = create_literature("left", "Title", LiteratureType::Article);
        let mut right = create_literature("right", "Title", LiteratureType::Article);
        for (lit, id) in [(&mut left, "left-main"), (&mut right, "right-main")] {
            let mut attachment = create_attachment(
                id.into(),
                lit.id.clone(),
                String::new(),
                "main.pdf".into(),
                0,
            );
            attachment.is_main = true;
            lit.attachments.push(attachment);
        }
        left.attachments.push(create_attachment(
            "extra".into(),
            left.id.clone(),
            String::new(),
            "extra.pdf".into(),
            0,
        ));
        let mut pair = Pair::new(left, right, Language::En);
        assert!(pair.keep.contains("left-main"));
        assert!(!pair.keep.contains("right-main"));
        assert!(pair.keep.contains("extra"));
        pair.select_attachment("right-main", true, true);
        assert!(!pair.keep.contains("left-main"));
        assert!(pair.keep.contains("right-main"));
        pair.select_attachment("right-main", true, false);
        assert!(!pair.keep.contains("right-main"));
        pair.select_attachment("extra", false, false);
        assert!(!pair.keep.contains("extra"));
    }

    #[test]
    fn primary_identity_and_field_sources_are_independent_and_all_attachments_start_retained() {
        let mut a = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "A",
            LiteratureType::Article,
        );
        let mut b = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "B",
            LiteratureType::Article,
        );
        for lit in [&mut a, &mut b] {
            lit.attachments.push(create_attachment(
                uuid::Uuid::new_v4().to_string(),
                lit.id.clone(),
                String::new(),
                "same.pdf".into(),
                100,
            ));
        }
        let mut pair = Pair::new(a, b, Language::En);
        assert_eq!(pair.keep.len(), 2);
        pair.master_right = true;
        let (master, source) = pair.master_and_source();
        assert_eq!(master.id, pair.right.id);
        assert_eq!(source.id, pair.left.id);
        let merged = metadata::apply_to(master, &pair.left, &pair.right, &pair.fields);
        assert_eq!(merged.id, pair.right.id);
        assert_eq!(merged.title, pair.left.title);
        assert_eq!(merged.attachments, pair.right.attachments);
    }

    #[test]
    fn duplicate_merge_defaults_to_the_present_value_for_either_primary() {
        let mut left = create_literature("left", "Title", LiteratureType::Article);
        let mut right = create_literature("right", "Title", LiteratureType::Article);
        left.url = Some("https://example.com".into());
        right.doi = Some("10.1000/example".into());
        let mut pair = Pair::new(left, right, Language::En);
        for master_right in [false, true] {
            pair.master_right = master_right;
            let (master, _) = pair.master_and_source();
            let merged = metadata::apply_to(master, &pair.left, &pair.right, &pair.fields);
            assert_eq!(merged.doi.as_deref(), Some("10.1000/example"));
            assert_eq!(merged.url.as_deref(), Some("https://example.com"));
        }
    }

    #[test]
    fn three_member_group_keeps_stable_list_identity_and_uses_the_reloaded_primary() {
        let a = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "A",
            LiteratureType::Article,
        );
        let b = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "B",
            LiteratureType::Article,
        );
        let c = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "C",
            LiteratureType::Article,
        );
        let mut group = Group {
            id: a.id.clone(),
            title: a.title.clone(),
            members: vec![a.clone(), b.clone(), c.clone()],
            pair: None,
            error: None,
        };
        let mut saved_b = b.clone();
        saved_b.title = "Reloaded merged title".into();
        saved_b.version = 8;
        group.advance(saved_b.clone(), &a.id);
        assert_eq!(group.id, a.id);
        assert_eq!(group.title, a.title);
        assert_eq!(group.members, vec![saved_b.clone(), c.clone()]);
        let next_pair = Pair::new(
            group.members[0].clone(),
            group.members[1].clone(),
            Language::En,
        );
        assert_eq!(next_pair.left, saved_b);
        assert_eq!(next_pair.right, c);
    }
}
