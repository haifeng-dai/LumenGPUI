//! `MainApp` 领域方法的精简兼容委托。
//!
//! 所有业务逻辑均已下沉至 `crate::domains::*`，本文件仅保留仍有视图/同步审核调用的薄转发入口。

use std::path::Path;

use anyhow::Result;
use models::Literature;
use models::library_export::{LibraryExportReport, LibraryImportReport};

use super::MainApp;
use crate::domains::{BatchRenameSummary, SyncConflictReferences};

impl MainApp {
    // ── LiteratureDomainService ───────────────────────────

    pub fn update_literature(&self, lit: Literature) -> Result<()> {
        self.literature_domain.update_literature(lit)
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

    pub fn batch_rename_files(&self, template: &str) -> Result<BatchRenameSummary> {
        self.literature_domain.batch_rename_files(template)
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

    pub fn refresh_feed(&self, id: &str) -> Result<()> {
        self.subscription_domain.refresh_feed(id)
    }

    pub fn set_feed_item_read_status(&self, id: &str, is_read: bool) -> Result<()> {
        self.subscription_domain
            .set_feed_item_read_status(id, is_read)
    }

    pub fn delete_selected_feed_items(&self, ids: Vec<String>) -> Result<()> {
        self.subscription_domain.delete_selected_feed_items(ids)
    }

    // ── DuplicateReviewDomainService ──────────────────────

    pub fn literature_for_review(&self, id: &str) -> Result<Literature> {
        self.duplicate_review_domain.literature_for_review(id)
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
