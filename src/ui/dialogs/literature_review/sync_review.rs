mod data;
mod format;
mod view;

use super::open_review_dialog;
use crate::ui::{
    notification::{NotificationType, show_notification},
    views::main_window::MainWindow,
};
use data::{Entry, GroupKey, Item, ItemKey};
use gpui::{AnyWindowHandle, App, ScrollHandle, WeakEntity, Window, prelude::*};
use gpui_component::WindowExt;
use i18n::{I18nKey, t};
use services::{
    app::{MainApp, SyncConflictReferences},
    sync::SyncError,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Default)]
struct ReadErrors {
    database: bool,
    files: bool,
    references: bool,
}

impl ReadErrors {
    fn any(&self) -> bool {
        self.database || self.files || self.references
    }
}

#[derive(Clone, Copy)]
enum FileAction {
    KeepLocal,
    TakeRemote,
    Recheck,
}

struct SyncReview {
    app: Arc<MainApp>,
    owner: WeakEntity<MainWindow>,
    window_handle: AnyWindowHandle,
    items: Vec<Item>,
    references: SyncConflictReferences,
    read_errors: ReadErrors,
    titles: HashMap<GroupKey, String>,
    selected_group: Option<GroupKey>,
    selected_item: Option<ItemKey>,
    pending: HashSet<ItemKey>,
    only_differences: bool,
    list_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    notice: Option<String>,
}

pub(crate) fn open_sync_review(
    app: Arc<MainApp>,
    owner: WeakEntity<MainWindow>,
    window: &mut Window,
    cx: &mut App,
) {
    let lang = app.current_language();
    let mut review = SyncReview {
        app,
        owner,
        window_handle: window.window_handle(),
        items: Vec::new(),
        references: SyncConflictReferences::default(),
        read_errors: ReadErrors::default(),
        titles: HashMap::new(),
        selected_group: None,
        selected_item: None,
        pending: HashSet::new(),
        only_differences: true,
        list_scroll: ScrollHandle::new(),
        detail_scroll: ScrollHandle::new(),
        notice: None,
    };
    review.reload();
    if review.complete() {
        return;
    }
    let view = cx.new(|_| review);
    open_review_dialog(view, lang, window, cx);
}

impl SyncReview {
    /// Each source replaces only its own successfully read snapshot. Failed reads retain cached facts.
    fn reload(&mut self) {
        let mut entries: Vec<_> = self.items.iter().map(|item| item.entry.clone()).collect();
        match self.app.list_database_sync_conflicts() {
            Ok(records) => {
                entries.retain(|entry| !matches!(entry, Entry::Database(_)));
                entries.extend(records.into_iter().map(Entry::Database));
                self.read_errors.database = false;
            }
            Err(_) => self.read_errors.database = true,
        }
        match self.app.list_attachment_file_conflicts() {
            Ok(records) => {
                entries.retain(|entry| !matches!(entry, Entry::File(_)));
                entries.extend(records.into_iter().map(Entry::File));
                self.read_errors.files = false;
            }
            Err(_) => self.read_errors.files = true,
        }
        let (literature_ids, attachment_ids) = data::reference_ids(&entries);
        match self
            .app
            .sync_conflict_references(&literature_ids, &attachment_ids)
        {
            Ok(references) => {
                self.references = references;
                self.read_errors.references = false;
            }
            Err(_) => self.read_errors.references = true,
        }
        let lang = self.app.current_language();
        let mut items = Vec::new();
        for entry in entries {
            let mut item = data::build(entry, &self.references, lang);
            if let Some(old) = self.items.iter().find(|old| old.key == item.key) {
                item.retain_state(old);
            }
            let title = data::group_title(&item, &self.references);
            let cached_title = self.titles.entry(item.group.clone()).or_default();
            if cached_title.is_empty() {
                *cached_title = title;
            }
            items.push(item);
        }
        items.sort_by_key(|item| item.key.clone());
        self.items = items;
        self.reconcile_selection();
    }

    fn reconcile_selection(&mut self) {
        if !self
            .items
            .iter()
            .any(|item| Some(&item.group) == self.selected_group.as_ref())
        {
            self.selected_group = None;
            self.selected_item = None;
        } else if !self.items.iter().any(|item| {
            Some(&item.group) == self.selected_group.as_ref()
                && Some(&item.key) == self.selected_item.as_ref()
        }) {
            self.selected_item = self
                .items
                .iter()
                .find(|item| Some(&item.group) == self.selected_group.as_ref())
                .map(|item| item.key.clone());
        }
    }

    fn complete(&self) -> bool {
        self.items.is_empty() && !self.read_errors.any()
    }

    fn busy(&self, key: &ItemKey) -> bool {
        match key {
            ItemKey::Database(_, _) => self.pending.contains(key),
            ItemKey::File(id, _, _) => self
                .pending
                .iter()
                .any(|key| matches!(key, ItemKey::File(other, _, _) if id == other)),
        }
    }

    fn can_select(&self, item: &Item) -> bool {
        item.problem.is_none()
            && !item.legacy()
            && !self.busy(&item.key)
            && match &item.entry {
                Entry::Database(_) => !self.read_errors.database,
                Entry::File(_) => !self.read_errors.files && !self.read_errors.references,
            }
    }

    fn select_source(&mut self, expected_key: &ItemKey, choice: bool, cx: &mut Context<Self>) {
        if self.selected_item.as_ref() != Some(expected_key) {
            return;
        }
        if let Some(index) = self
            .items
            .iter()
            .position(|item| Some(&item.key) == self.selected_item.as_ref())
            && self.can_select(&self.items[index])
        {
            self.items[index].set_choice(Some(choice));
            self.items[index].action_error = None;
            cx.notify();
        }
    }

    fn finish(&mut self, key: &ItemKey, error: Option<String>, cx: &mut Context<Self>) -> bool {
        self.pending.remove(key);
        self.reload();
        let succeeded = error.is_none();
        if let Some(error) = error {
            if let Some(item) = self.items.iter_mut().find(|item| &item.key == key) {
                item.set_choice(None);
                item.action_error = Some(error);
            } else {
                self.notice = Some(error);
            }
        }
        cx.notify();
        succeeded && self.complete()
    }

    fn apply(&mut self, expected_key: &ItemKey, cx: &mut Context<Self>) {
        if self.selected_item.as_ref() != Some(expected_key) {
            return;
        }
        let Some(item) = self
            .items
            .iter()
            .find(|item| Some(&item.key) == self.selected_item.as_ref())
        else {
            return;
        };
        if !self.can_select(item) {
            return;
        }
        let Some(remote) = item.choice else {
            return;
        };
        match item.entry.clone() {
            Entry::Database(expected) => {
                let key = item.key.clone();
                self.pending.insert(key.clone());
                let completion = if remote {
                    self.app.choose_remote_database_conflict(expected)
                } else {
                    self.app.keep_local_database_conflict(expected)
                };
                let lang = self.app.current_language();
                let window_handle = self.window_handle;
                cx.notify();
                cx.spawn(async move |view, cx| {
                    let result = completion.await.unwrap_or(Err(SyncError::SetupInterrupted));
                    let message = result
                        .err()
                        .filter(|error| *error != SyncError::Cancelled)
                        .map(|error| {
                            crate::ui::dialogs::sync_status::sync_error_text(error, lang)
                                .to_string()
                        });
                    let update_result =
                        view.update(cx, |view, cx| view.finish(&key, message.clone(), cx));
                    let view_dropped = update_result.is_err();
                    let should_close = update_result.unwrap_or(false);
                    if should_close {
                        cx.update(|cx| {
                            let _ =
                                window_handle.update(cx, |_, window, cx| window.close_dialog(cx));
                        });
                    }
                    if view_dropped && let Some(message) = message {
                        cx.update(|cx| show_notification(NotificationType::Warning, message, cx));
                    }
                })
                .detach();
            }
            Entry::File(_) => self.file_action(
                expected_key,
                if remote {
                    FileAction::TakeRemote
                } else {
                    FileAction::KeepLocal
                },
                cx,
            ),
        }
    }

    fn file_action(&mut self, expected_key: &ItemKey, action: FileAction, cx: &mut Context<Self>) {
        if self.selected_item.as_ref() != Some(expected_key) {
            return;
        }
        let Some(item) = self
            .items
            .iter()
            .find(|item| Some(&item.key) == self.selected_item.as_ref())
        else {
            return;
        };
        if self.busy(&item.key) || item.legacy() || self.read_errors.files {
            return;
        }
        if !matches!(action, FileAction::Recheck) && !self.can_select(item) {
            return;
        }
        let Entry::File(conflict) = item.entry.clone() else {
            return;
        };
        let key = item.key.clone();
        self.pending.insert(key.clone());
        let app = self.app.clone();
        let owner = self.owner.clone();
        let lang = app.current_language();
        let window_handle = self.window_handle;
        let reopen = if matches!(action, FileAction::TakeRemote) {
            owner.upgrade().and_then(|main| {
                main.update(cx, |main, cx| {
                    main.close_attachment_reader_for_update(&conflict.attachment_id, cx)
                })
            })
        } else {
            None
        };
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = async {
                if let Some((_, path)) = &reopen {
                    services::pdf::wait_for_document_close(path).await?;
                }
                let (id, target, reason) = (
                    &conflict.attachment_id,
                    &conflict.target_fingerprint,
                    &conflict.reason,
                );
                match action {
                    FileAction::KeepLocal => {
                        app.resolve_attachment_file_conflict_keep_local(id, target, reason)
                            .await
                    }
                    FileAction::TakeRemote => {
                        app.resolve_attachment_file_conflict_take_remote(id, target, reason)
                            .await
                    }
                    FileAction::Recheck => app
                        .recheck_attachment_file_conflict(id, target, reason)
                        .await
                        .map(|_| ()),
                }
            }
            .await;
            let succeeded = result.is_ok();
            let message = result.err().map(|error| {
                crate::ui::dialogs::sync_status::sync_error_text(
                    SyncError::from_error(&error),
                    lang,
                )
                .to_string()
            });
            let update_result = view.update(cx, |view, cx| view.finish(&key, message.clone(), cx));
            let view_dropped = update_result.is_err();
            let should_close = update_result.unwrap_or(false);
            if should_close {
                cx.update(|cx| {
                    let _ = window_handle.update(cx, |_, window, cx| window.close_dialog(cx));
                });
            }
            if view_dropped && let Some(message) = message {
                cx.update(|cx| show_notification(NotificationType::Warning, message, cx));
            }
            if succeeded
                && let Some((literature, path)) = reopen
                && let Some(main) = owner.upgrade()
            {
                cx.update(|cx| {
                    main.update(cx, |main, cx| {
                        main.open_pdf_viewer_with_path(
                            literature,
                            Some(&conflict.attachment_id),
                            Some(path),
                            cx,
                        )
                    })
                });
            }
        })
        .detach();
    }

    fn reveal_recovery(&self, expected_key: &ItemKey, cx: &mut Context<Self>) {
        if self.selected_item.as_ref() != Some(expected_key) {
            return;
        }
        let Some(item) = self
            .items
            .iter()
            .find(|item| Some(&item.key) == self.selected_item.as_ref())
        else {
            return;
        };
        let Entry::File(c) = &item.entry else {
            return;
        };
        match self
            .app
            .sync_service
            .attachment_recovery_directories(&c.attachment_id)
        {
            Ok(paths) => {
                for path in paths {
                    cx.reveal_path(&path.join("recovery.json"));
                }
            }
            Err(error) => show_notification(
                NotificationType::Warning,
                crate::ui::dialogs::sync_status::sync_error_message(
                    &error,
                    self.app.current_language(),
                ),
                cx,
            ),
        }
    }
}
