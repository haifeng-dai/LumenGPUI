use std::collections::HashSet;
use std::fmt::{Display, Formatter};
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use log::{debug, error, info, warn};
use models::constructors::create_folder;
use models::library_export::{LibraryExportReport, LibraryImportReport};
use models::{FolderType, Literature, LiteratureNote};
use uuid::Uuid;

use crate::context::AppContext;
use crate::library::{
    BatchRenameFailure, FolderService, LiteratureService, TagService, export_library,
    import_library,
};

#[derive(Debug, Default)]
pub struct BatchRenameSummary {
    pub success: usize,
    pub skipped: usize,
    pub failures: Vec<BatchRenameFailure>,
}

#[derive(Debug)]
pub struct BatchRenameSaveError {
    pub detail: String,
    pub renamed_count: usize,
}

impl Display for BatchRenameSaveError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "batch rename save failed: {}", self.detail)
    }
}

impl std::error::Error for BatchRenameSaveError {}

/// 根据 `target_id` 是否属于选中的 ID 集合，决定批量操作的目标集合。
#[must_use]
pub fn resolve_smart_targets(target_id: &str, selected_ids: &HashSet<String>) -> Vec<String> {
    if selected_ids.contains(target_id) {
        selected_ids.iter().cloned().collect()
    } else {
        vec![target_id.to_string()]
    }
}

/// 文献、文件夹、笔记与文献库备份领域服务。
pub struct LiteratureDomainService {
    ctx: Arc<AppContext>,
    literature_service: Arc<LiteratureService>,
    folder_service: Arc<FolderService>,
    tag_service: Arc<TagService>,
    notify_data_changed: Arc<dyn Fn() + Send + Sync>,
}

impl LiteratureDomainService {
    #[must_use]
    pub fn new(
        ctx: Arc<AppContext>,
        literature_service: Arc<LiteratureService>,
        folder_service: Arc<FolderService>,
        tag_service: Arc<TagService>,
        notify_data_changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            ctx,
            literature_service,
            folder_service,
            tag_service,
            notify_data_changed,
        }
    }

    fn op_notify<R>(&self, op: impl FnOnce() -> Result<R>) -> Result<R> {
        let res = op()?;
        (self.notify_data_changed)();
        Ok(res)
    }

    pub fn add_literature(&self, lit: Literature) -> Result<()> {
        debug!(
            "LiteratureDomainService: 添加文献 '{}' (id={})",
            lit.title.chars().take(40).collect::<String>(),
            lit.id
        );
        self.op_notify(|| {
            self.literature_service.save_literature(
                self.ctx.db().clone(),
                self.ctx.data_changed_notify(),
                lit,
            )
        })
    }

    pub fn update_literature(&self, lit: Literature) -> Result<()> {
        debug!(
            "LiteratureDomainService: 更新文献 '{}' (id={})",
            lit.title.chars().take(40).collect::<String>(),
            lit.id
        );
        let template = self.ctx.config_snapshot().filename_template;
        let attachments_root = self.ctx.file_manager().get_attachments_dir();
        let _renamed = self.literature_service.update_literature_details(
            self.ctx.db().clone(),
            self.ctx.data_changed_notify(),
            &template,
            &attachments_root,
            lit,
        )?;
        (self.notify_data_changed)();
        Ok(())
    }

    fn delete_literature_inner(&self, id: &str) -> Result<()> {
        let in_trash = self.ctx.db().get_literature(id)?.is_some_and(|lit| {
            lit.folder_ids
                .contains(&models::ids::FOLDER_TRASH.to_string())
        });
        if in_trash {
            info!("LiteratureDomainService: 物理删除文献 (id={id})");
            self.literature_service.delete_literature(
                self.ctx.db(),
                self.ctx.local_state_manager(),
                |p| self.ctx.file_manager().trash_file(p),
                id,
            )?;
        } else {
            info!("LiteratureDomainService: 移动文献到回收站 (id={id})");
            self.literature_service.set_literature_folders(
                self.ctx.db(),
                id,
                vec![models::ids::FOLDER_TRASH.to_string()],
            )?;
        }
        Ok(())
    }

    /// 批量删除，只发一次 `notify_data_changed`。
    pub fn batch_delete_literatures(&self, ids: &[String]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        info!("LiteratureDomainService: 批量删除 {} 篇文献", ids.len());
        for id in ids {
            self.delete_literature_inner(id)?;
        }
        (self.notify_data_changed)();
        Ok(())
    }

    pub fn delete_literature_by_id(&self, id: &str) -> Result<()> {
        info!("LiteratureDomainService: 删除单篇文献 (id={id})");
        self.op_notify(|| self.delete_literature_inner(id))
    }

    pub fn delete_selected_literatures(&self, ids: Vec<String>) -> Result<()> {
        debug!(
            "LiteratureDomainService: 删除选中文献集合 ({} 篇)",
            ids.len()
        );
        self.batch_delete_literatures(&ids)
    }

    pub fn empty_trash(&self) -> Result<()> {
        let ids: Vec<String> = self
            .ctx
            .db()
            .get_literatures_by_folder(models::ids::FOLDER_TRASH)?
            .iter()
            .map(|l| l.id.clone())
            .collect();
        if ids.is_empty() {
            debug!("LiteratureDomainService: 清空回收站，但回收站为空");
            return Ok(());
        }
        info!(
            "LiteratureDomainService: 清空回收站，共 {} 篇文献",
            ids.len()
        );
        self.batch_delete_literatures(&ids)
    }

    pub fn add_folder(&self, parent_id: Option<String>, new_id: Option<String>) -> Result<()> {
        info!("LiteratureDomainService: 添加文件夹 (parent={parent_id:?})");
        let mut folder = create_folder(
            new_id.unwrap_or_else(|| Uuid::new_v4().to_string()),
            "",
            FolderType::Custom,
        );
        folder.parent_id = parent_id;
        self.op_notify(|| self.folder_service.save_folder(self.ctx.db(), folder))
    }

    pub fn delete_folder(&self, id: &str) -> Result<()> {
        info!("LiteratureDomainService: 删除文件夹 (id={id})");
        self.op_notify(|| {
            self.folder_service.delete_folder(
                self.ctx.db(),
                || (self.notify_data_changed)(),
                id,
                true,
            )
        })
    }

    pub fn rename_folder(&self, id: &str, name: String) -> Result<()> {
        debug!("LiteratureDomainService: 重命名文件夹 (id={id}) -> '{name}'");
        self.op_notify(|| {
            self.folder_service
                .update_folder_name(self.ctx.db(), id, name)
        })
    }

    pub fn move_folder(&self, id: &str, parent_id: Option<String>) -> Result<()> {
        info!("LiteratureDomainService: 移动文件夹 (id={id}) -> parent={parent_id:?}");
        self.op_notify(|| {
            self.folder_service
                .move_folder(self.ctx.db(), id, parent_id)
        })
    }

    pub fn add_literature_to_folder(&self, lit_id: &str, folder_id: &str) -> Result<()> {
        debug!("LiteratureDomainService: 添加文献到文件夹 lit={lit_id}, folder={folder_id}");
        self.op_notify(|| {
            self.literature_service
                .add_literature_to_folder(self.ctx.db(), lit_id, folder_id)
        })
    }

    pub fn remove_literature_from_folder(&self, lit_id: &str, folder_id: &str) -> Result<()> {
        debug!("LiteratureDomainService: 从文件夹移除文献 lit={lit_id}, folder={folder_id}");
        self.op_notify(|| {
            self.literature_service
                .remove_literature_from_folder(self.ctx.db(), lit_id, folder_id)
        })
    }

    pub fn restore_literature(&self, lit_id: &str, target: Option<&str>) -> Result<()> {
        debug!("LiteratureDomainService: 恢复文献 lit={lit_id}, target={target:?}");
        self.op_notify(|| {
            self.literature_service.remove_literature_from_folder(
                self.ctx.db(),
                lit_id,
                models::ids::FOLDER_TRASH,
            )?;
            if let Some(f) = target {
                self.literature_service
                    .add_literature_to_folder(self.ctx.db(), lit_id, f)?;
            }
            Ok(())
        })
    }

    pub fn merge_literature_relations(&self, source_id: &str, target_id: &str) -> Result<()> {
        info!("LiteratureDomainService: 合并文献关系 source={source_id} -> target={target_id}");
        self.op_notify(|| {
            self.ctx
                .db()
                .merge_literature_relations(source_id, target_id)?;
            Ok(())
        })
    }

    pub fn smart_delete_literature(&self, id: &str, selected_ids: &HashSet<String>) -> Result<()> {
        let targets = resolve_smart_targets(id, selected_ids);
        self.batch_delete_literatures(&targets)
    }

    pub fn smart_add_literatures_to_folder(
        &self,
        id: &str,
        folder_id: &str,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        self.op_notify(|| {
            for aid in resolve_smart_targets(id, selected_ids) {
                self.literature_service
                    .add_literature_to_folder(self.ctx.db(), &aid, folder_id)?;
            }
            Ok(())
        })
    }

    pub fn smart_remove_literatures_from_folder(
        &self,
        id: &str,
        folder_id: &str,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        self.op_notify(|| {
            for aid in resolve_smart_targets(id, selected_ids) {
                self.literature_service.remove_literature_from_folder(
                    self.ctx.db(),
                    &aid,
                    folder_id,
                )?;
            }
            Ok(())
        })
    }

    pub fn smart_restore_literatures(
        &self,
        id: &str,
        folder_id: Option<&str>,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        for aid in resolve_smart_targets(id, selected_ids) {
            self.restore_literature(&aid, folder_id)?;
        }
        Ok(())
    }

    // ── 笔记 CRUD ─────────────────────────────────────────

    #[must_use]
    pub fn list_notes(&self, literature_id: &str) -> Vec<LiteratureNote> {
        self.literature_service
            .list_notes(self.ctx.db(), literature_id)
    }

    #[must_use]
    pub fn create_note(&self, literature_id: &str, title: &str) -> Option<String> {
        self.literature_service
            .create_note(self.ctx.db(), literature_id, title)
    }

    #[must_use]
    pub fn update_note(&self, note_id: &str, title: Option<&str>, content: Option<&str>) -> bool {
        self.literature_service
            .update_note(self.ctx.db(), note_id, title, content)
    }

    #[must_use]
    pub fn delete_note(&self, note_id: &str) -> bool {
        self.literature_service.delete_note(self.ctx.db(), note_id)
    }

    // ── 标签服务入口 ──────────────────────────────────────

    #[must_use]
    pub fn tag_service(&self) -> &Arc<TagService> {
        &self.tag_service
    }

    // ── 批量重命名 ────────────────────────────────────────

    /// 批量重命名所有未删除文献的本地附件。
    pub fn batch_rename_files(&self, template: &str) -> Result<BatchRenameSummary> {
        let attachments_root = self.ctx.file_manager().get_attachments_dir();
        let literatures = self.ctx.db().get_all_literatures()?;
        let mut summary = BatchRenameSummary::default();
        let mut persisted_changes = false;

        for mut literature in literatures {
            let original_paths = literature
                .attachments
                .iter()
                .map(|attachment| (attachment.id.clone(), attachment.file_path.clone()))
                .collect::<std::collections::HashMap<_, _>>();
            let stats = self.literature_service.rename_local_attachments(
                &mut literature,
                template,
                &attachments_root,
            );
            summary.success += stats.success;
            summary.skipped += stats.skipped;
            summary.failures.extend(stats.failures);

            if stats.success > 0 {
                let literature_id = literature.id.clone();
                let renamed_paths = stats
                    .renamed
                    .iter()
                    .filter_map(|(id, _)| {
                        let old = original_paths.get(id)?;
                        let new = literature
                            .attachments
                            .iter()
                            .find(|attachment| &attachment.id == id)?;
                        Some((old.clone(), new.file_path.clone()))
                    })
                    .collect::<Vec<_>>();
                match self.literature_service.save_literature(
                    self.ctx.db().clone(),
                    self.ctx.data_changed_notify(),
                    literature,
                ) {
                    Ok(()) => persisted_changes = true,
                    Err(err) => {
                        let restore_failures =
                            LiteratureService::restore_renamed_paths(&renamed_paths);
                        let detail = if restore_failures.is_empty() {
                            err.to_string()
                        } else {
                            format!(
                                "{err}; attachment restore failed: {}",
                                restore_failures.join("; ")
                            )
                        };
                        error!(
                            "批量重命名保存失败: 文献={}, 本篇已改名={}, 底层错误={err}",
                            literature_id, stats.success
                        );
                        for failure in &summary.failures {
                            warn!("LiteratureDomainService: 保存失败前已收集失败项: {failure:?}");
                        }
                        if persisted_changes {
                            (self.notify_data_changed)();
                        }
                        return Err(anyhow::Error::new(BatchRenameSaveError {
                            detail,
                            renamed_count: restore_failures.len(),
                        }));
                    }
                }
            }
        }

        if persisted_changes {
            (self.notify_data_changed)();
        }
        for failure in &summary.failures {
            warn!("LiteratureDomainService: 批量重命名失败项: {failure:?}");
        }
        info!(
            "LiteratureDomainService: 批量重命名完成，成功 {}, 跳过 {}, 失败 {}",
            summary.success,
            summary.skipped,
            summary.failures.len()
        );
        Ok(summary)
    }

    // ── 文献库导出/导入备份 ────────────────────────────────

    /// 将当前有效文献库导出到 `parent_dir` 下的时间戳包根目录。
    pub fn export_library_to(&self, parent_dir: &Path) -> Result<LibraryExportReport> {
        let attachments_dir = self.ctx.file_manager().get_attachments_dir();
        export_library(self.ctx.db(), &attachments_dir, parent_dir)
    }

    /// 将导出包合并导入当前库（v2：文献 id 冲突则新建，词表按名收敛）。
    ///
    /// 导入后按当前 `filename_template` 对本次文献附件执行一次模板重命名。
    /// 不自动查重。`selected` 可为包根或父目录。
    pub fn import_library_from(&self, selected: &Path) -> Result<LibraryImportReport> {
        let attachments_dir = self.ctx.file_manager().get_attachments_dir();
        let template = self.ctx.config_snapshot().filename_template;
        let report = import_library(self.ctx.db(), &attachments_dir, selected, &template)?;
        self.ctx.notify_data_changed();
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::MainApp;
    use models::{
        constructors::{create_attachment, create_literature},
        local_state::AppUiState,
    };
    use std::fs;
    use std::sync::{Mutex, RwLock};

    fn build_domain_fixture() -> (LiteratureDomainService, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("lumen-lit-domain-{}", Uuid::new_v4()));
        fs::create_dir_all(root.join("attachments")).unwrap();
        let db = Arc::new(database::Database::new(":memory:").unwrap());
        let local_state_manager =
            Arc::new(database::state::LocalStateManager::new(root.join("state")));
        local_state_manager.init().unwrap();
        let mut config = crate::config::default_app_config();
        config.base_dir = root.join("config");
        config.attachment_path = root.join("attachments");
        let file_manager = file::LocalFileManager::new(config.attachment_path.clone()).unwrap();
        let ctx = Arc::new(AppContext::new(
            db,
            Arc::new(RwLock::new(AppUiState::default())),
            local_state_manager,
            file_manager,
            config,
            Arc::new(Mutex::new(None)),
        ));
        let svc = LiteratureDomainService::new(
            ctx,
            Arc::new(LiteratureService::new()),
            Arc::new(FolderService::new()),
            Arc::new(TagService::new()),
            Arc::new(|| {}),
        );
        (svc, root)
    }

    #[test]
    fn note_crud_roundtrip_via_domain_service() {
        let (svc, root) = build_domain_fixture();
        let lit = create_literature("lit-note-1", "Note Paper");
        svc.add_literature(lit).unwrap();

        let note_id = svc
            .create_note("lit-note-1", "AI Summary")
            .expect("create note");
        assert!(svc.update_note(&note_id, None, Some("Summary content")));
        let notes = svc.list_notes("lit-note-1");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].content, "Summary content");

        assert!(svc.delete_note(&note_id));
        assert!(svc.list_notes("lit-note-1").is_empty());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolve_smart_targets_respects_selection_membership() {
        let selected: HashSet<String> = ["a".to_string(), "b".to_string()].into_iter().collect();
        let mut inside = resolve_smart_targets("a", &selected);
        inside.sort();
        assert_eq!(inside, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(resolve_smart_targets("c", &selected), vec!["c".to_string()]);
    }

    #[test]
    fn batch_rename_button_entry_uses_the_supplied_draft_template() {
        let temp_dir =
            std::env::temp_dir().join(format!("lumen-batch-button-{}", uuid::Uuid::new_v4()));
        let mut config = crate::config::default_app_config();
        config.base_dir = temp_dir.join("config");
        config.attachment_path = temp_dir.join("attachments");
        config.filename_template = "Saved-{title}".into();

        let local_state_manager = Arc::new(database::state::LocalStateManager::new(
            config.base_dir.clone(),
        ));
        local_state_manager.init().unwrap();
        let (app, _sync_rx) = MainApp::new(config, local_state_manager, AppUiState::default());

        let literature_id = uuid::Uuid::new_v4().to_string();
        let file_path = app
            .ctx
            .file_manager()
            .get_attachments_dir()
            .join("old_ab12.pdf");
        fs::write(&file_path, b"temporary PDF fixture").unwrap();
        let mut literature = create_literature(literature_id.clone(), "Paper");
        let mut attachment = create_attachment(
            uuid::Uuid::new_v4().to_string(),
            literature_id,
            file_path.to_string_lossy().into_owned(),
            "old_ab12.pdf".into(),
            fs::metadata(&file_path).unwrap().len(),
        );
        attachment.is_main = true;
        literature.attachments.push(attachment);
        app.db.insert_literature(&literature).unwrap();

        // The saved config uses Saved-{title}; the settings button supplies its current draft.
        let summary = app.batch_rename_files("Draft-{title}").unwrap();
        assert_eq!(summary.success, 1);
        assert_eq!(summary.skipped, 0);
        assert!(summary.failures.is_empty());
        assert!(!file_path.exists());
        let renamed_path = app
            .ctx
            .file_manager()
            .get_attachments_dir()
            .join("Draft-Paper_ab12.pdf");
        assert!(renamed_path.is_file());
        let persisted = app.db.get_literature(&literature.id).unwrap().unwrap();
        assert_eq!(
            persisted.attachments[0].file_path,
            renamed_path.to_string_lossy()
        );

        drop(app);
        fs::remove_dir_all(temp_dir).unwrap();
    }
}
