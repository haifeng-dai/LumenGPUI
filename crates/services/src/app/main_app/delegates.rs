//! `MainApp` 非同步领域方法的薄兼容委托。
//!
//! 所有业务逻辑均已下沉至 `crate::domains::*`，本文件仅保留 1 行转发以维持既有调用方兼容，
//! 便于 Phase 4/5 渐进迁移。

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use models::library_export::{LibraryExportReport, LibraryImportReport};
use models::{Attachment, FetchSource, Literature};

use super::MainApp;
use crate::domains::{
    BatchRenameSummary, LiteratureMergeFailure, SyncConflictReferences, resolve_smart_targets,
};
use crate::feed::SubscriptionRefreshResult;

impl MainApp {
    // ── LiteratureDomainService ───────────────────────────

    pub fn add_literature(&self, lit: Literature) -> Result<()> {
        self.literature_domain.add_literature(lit)
    }

    pub fn update_literature(&self, lit: Literature) -> Result<()> {
        self.literature_domain.update_literature(lit)
    }

    pub fn batch_delete_literatures(&self, ids: &[String]) -> Result<()> {
        self.literature_domain.batch_delete_literatures(ids)
    }

    pub fn delete_literature_by_id(&self, id: &str) -> Result<()> {
        self.literature_domain.delete_literature_by_id(id)
    }

    pub fn delete_selected_literatures(&self, ids: Vec<String>) -> Result<()> {
        self.literature_domain.delete_selected_literatures(ids)
    }

    pub fn empty_trash(&self) -> Result<()> {
        self.literature_domain.empty_trash()
    }

    pub fn add_folder(&self, parent_id: Option<String>, new_id: Option<String>) -> Result<()> {
        self.literature_domain.add_folder(parent_id, new_id)
    }

    pub fn delete_folder(&self, id: &str) -> Result<()> {
        self.literature_domain.delete_folder(id)
    }

    pub fn rename_folder(&self, id: &str, name: String) -> Result<()> {
        self.literature_domain.rename_folder(id, name)
    }

    pub fn move_folder(&self, id: &str, parent_id: Option<String>) -> Result<()> {
        self.literature_domain.move_folder(id, parent_id)
    }

    pub fn add_literature_to_folder(&self, lit_id: &str, f_id: &str) -> Result<()> {
        self.literature_domain
            .add_literature_to_folder(lit_id, f_id)
    }

    pub fn remove_literature_from_folder(&self, lit_id: &str, f_id: &str) -> Result<()> {
        self.literature_domain
            .remove_literature_from_folder(lit_id, f_id)
    }

    pub fn restore_literature(&self, lit_id: &str, target: Option<&str>) -> Result<()> {
        self.literature_domain.restore_literature(lit_id, target)
    }

    pub fn merge_literature_relations(&self, source_id: &str, target_id: &str) -> Result<()> {
        self.literature_domain
            .merge_literature_relations(source_id, target_id)
    }

    pub fn batch_rename_files(&self, template: &str) -> Result<BatchRenameSummary> {
        self.literature_domain.batch_rename_files(template)
    }

    pub fn resolve_smart_targets(target_id: &str, selected_ids: &HashSet<String>) -> Vec<String> {
        resolve_smart_targets(target_id, selected_ids)
    }

    pub fn smart_delete_literature(&self, id: &str, selected_ids: &HashSet<String>) -> Result<()> {
        self.literature_domain
            .smart_delete_literature(id, selected_ids)
    }

    pub fn smart_add_literatures_to_folder(
        &self,
        id: &str,
        f: &str,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        self.literature_domain
            .smart_add_literatures_to_folder(id, f, selected_ids)
    }

    pub fn smart_remove_literatures_from_folder(
        &self,
        id: &str,
        f: &str,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        self.literature_domain
            .smart_remove_literatures_from_folder(id, f, selected_ids)
    }

    pub fn smart_restore_literatures(
        &self,
        id: &str,
        f: Option<&str>,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        self.literature_domain
            .smart_restore_literatures(id, f, selected_ids)
    }

    pub fn export_library_to(&self, parent_dir: &Path) -> Result<LibraryExportReport> {
        self.literature_domain.export_library_to(parent_dir)
    }

    pub fn import_library_from(&self, selected: &Path) -> Result<LibraryImportReport> {
        self.literature_domain.import_library_from(selected)
    }

    // ── AttachmentDomainService ───────────────────────────

    pub fn import_file_to_literature(
        &self,
        lit_id: &str,
        path: &Path,
        is_main: bool,
    ) -> Result<()> {
        self.attachment_domain
            .import_file_to_literature(lit_id, path, is_main)
    }

    pub fn open_attachment(&self, id: &str) -> Result<()> {
        self.attachment_domain.open_attachment(id)
    }

    pub fn open_literature_main_file(&self, id: &str) -> Result<()> {
        self.attachment_domain.open_literature_main_file(id)
    }

    pub fn delete_attachment_file(&self, id: &str) -> Result<()> {
        self.attachment_domain.delete_attachment_file(id)
    }

    pub fn get_attachment_by_id(&self, id: &str) -> Option<Attachment> {
        self.attachment_domain.get_attachment_by_id(id)
    }

    pub fn should_use_external_viewer(&self, path: &str) -> bool {
        self.attachment_domain.should_use_external_viewer(path)
    }

    pub fn check_local_files(&self) -> Result<(usize, Vec<String>)> {
        self.attachment_domain.check_local_files()
    }

    pub fn cleanup_orphaned_files(&self) -> Result<()> {
        self.attachment_domain.cleanup_orphaned_files()
    }

    // ── SubscriptionDomainService ─────────────────────────

    pub fn add_feed(self: Arc<Self>, name: String, url: String, interval: u32) -> Result<()> {
        self.subscription_domain.add_feed(name, url, interval)
    }

    pub fn update_feed(&self, id: String, name: String, url: String, interval: u32) -> Result<()> {
        self.subscription_domain
            .update_feed(id, name, url, interval)
    }

    pub fn refresh_feed(&self, id: &str) -> Result<()> {
        self.subscription_domain.refresh_feed(id)
    }

    pub fn refresh_all_subscriptions(
        &self,
    ) -> Result<tokio::sync::mpsc::Receiver<SubscriptionRefreshResult>> {
        self.subscription_domain.refresh_all_subscriptions()
    }

    pub fn delete_feed(&self, id: &str) -> Result<()> {
        self.subscription_domain.delete_feed(id)
    }

    pub fn set_feed_item_read_status(&self, id: &str, is_read: bool) -> Result<()> {
        self.subscription_domain
            .set_feed_item_read_status(id, is_read)
    }

    pub fn smart_toggle_feed_items_read(
        &self,
        id: &str,
        read: bool,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        self.subscription_domain
            .smart_toggle_feed_items_read(id, read, selected_ids)
    }

    pub fn delete_selected_feed_items(&self, ids: Vec<String>) -> Result<()> {
        self.subscription_domain.delete_selected_feed_items(ids)
    }

    pub fn add_feed_item_to_library(&self, id: &str) -> Result<String> {
        self.subscription_domain.add_feed_item_to_library(id)
    }

    pub fn import_feed_item_to_folder(
        &self,
        item_id: &str,
        folder_id: Option<&str>,
    ) -> Result<String> {
        self.subscription_domain
            .import_feed_item_to_folder(item_id, folder_id)
    }

    // ── MetadataFetchDomainService ────────────────────────

    pub async fn fetch_metadata_from_source(&self, source: FetchSource) -> Result<Literature> {
        self.metadata_fetch_domain
            .fetch_metadata_from_source(source)
            .await
    }

    // ── DuplicateReviewDomainService ──────────────────────

    pub fn find_duplicates(&self) -> Vec<Vec<Literature>> {
        self.duplicate_review_domain.find_duplicates()
    }

    pub fn literature_for_review(&self, id: &str) -> Result<Literature> {
        self.duplicate_review_domain.literature_for_review(id)
    }

    pub fn merge_duplicate_literature(
        &self,
        expected_master: &Literature,
        expected_source: &Literature,
        merged: Literature,
        keep: &HashSet<String>,
    ) -> std::result::Result<Literature, LiteratureMergeFailure> {
        self.duplicate_review_domain.merge_duplicate_literature(
            expected_master,
            expected_source,
            merged,
            keep,
        )
    }

    pub fn sync_conflict_references(
        &self,
        literature_ids: &[String],
        attachment_ids: &[String],
    ) -> Result<SyncConflictReferences> {
        self.duplicate_review_domain
            .sync_conflict_references(literature_ids, attachment_ids)
    }
}
