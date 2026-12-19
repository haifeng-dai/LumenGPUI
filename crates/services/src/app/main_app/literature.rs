use anyhow::Result;
use log::{debug, error, info, warn};
use models::constructors::*;
use models::{FolderType, Literature};
use uuid::Uuid;

use super::MainApp;
use crate::library::BatchRenameFailure;
use std::fmt::{Display, Formatter};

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

impl MainApp {
    pub fn add_literature(&self, lit: Literature) -> Result<()> {
        debug!(
            "MainApp: 添加文献 '{}' (id={})",
            lit.title.chars().take(40).collect::<String>(),
            lit.id
        );
        self.op_notify(|| {
            self.literature_service.save_literature(
                self.ctx.db().clone(),
                self.data_changed_notify(),
                lit,
            )
        })?;
        Ok(())
    }

    pub fn update_literature(&self, lit: Literature) -> Result<()> {
        debug!(
            "MainApp: 更新文献 '{}' (id={})",
            lit.title.chars().take(40).collect::<String>(),
            lit.id
        );
        let template = self.ctx.config_snapshot().filename_template;
        let attachments_root = self.ctx.file_manager().get_attachments_dir();
        let _renamed = self.literature_service.update_literature_details(
            self.ctx.db().clone(),
            self.data_changed_notify(),
            &template,
            &attachments_root,
            lit,
        )?;
        self.notify_data_changed();
        Ok(())
    }

    /// 内部删除实现，不触发 notify（供批量方法复用）
    fn delete_literature_inner(&self, id: &str) -> Result<()> {
        let in_trash = self.ctx.db().get_literature(id)?.is_some_and(|lit| {
            lit.folder_ids
                .contains(&models::ids::FOLDER_TRASH.to_string())
        });
        if in_trash {
            info!("MainApp: 物理删除文献 (id={id})");
            self.literature_service.delete_literature(
                self.ctx.db(),
                self.ctx.local_state_manager(),
                |p| self.ctx.file_manager().trash_file(p),
                id,
            )?;
        } else {
            info!("MainApp: 移动文献到回收站 (id={id})");
            self.literature_service.set_literature_folders(
                self.ctx.db(),
                id,
                vec![models::ids::FOLDER_TRASH.to_string()],
            )?;
        }
        Ok(())
    }

    /// 批量删除，只发一次 notify_data_changed
    pub fn batch_delete_literatures(&self, ids: &[String]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        info!("MainApp: 批量删除 {} 篇文献", ids.len());
        for id in ids {
            self.delete_literature_inner(id)?;
        }
        self.notify_data_changed();
        Ok(())
    }

    pub fn delete_literature_by_id(&self, id: &str) -> Result<()> {
        info!("MainApp: 删除单篇文献 (id={id})");
        self.op_notify(|| self.delete_literature_inner(id))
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
            debug!("MainApp: 清空回收站，但回收站为空");
            return Ok(());
        }
        info!("MainApp: 清空回收站，共 {} 篇文献", ids.len());
        self.batch_delete_literatures(&ids)
    }

    pub fn add_folder(&self, parent_id: Option<String>, new_id: Option<String>) -> Result<()> {
        info!("MainApp: 添加文件夹 (parent={parent_id:?})");
        let folder = create_folder(
            new_id.unwrap_or_else(|| Uuid::new_v4().to_string()),
            "",
            FolderType::Custom,
        );
        let mut folder = folder;
        folder.parent_id = parent_id;
        self.op_notify(|| self.folder_service.save_folder(self.ctx.db(), folder))
    }

    pub fn delete_folder(&self, id: &str) -> Result<()> {
        info!("MainApp: 删除文件夹 (id={id})");
        self.op_notify(|| {
            self.folder_service
                .delete_folder(self.ctx.db(), || self.notify_data_changed(), id, true)
        })
    }
    pub fn rename_folder(&self, id: &str, name: String) -> Result<()> {
        debug!("MainApp: 重命名文件夹 (id={id}) -> '{name}'");
        self.op_notify(|| {
            self.folder_service
                .update_folder_name(self.ctx.db(), id, name)
        })
    }
    pub fn move_folder(&self, id: &str, parent_id: Option<String>) -> Result<()> {
        info!("MainApp: 移动文件夹 (id={id}) -> parent={parent_id:?}");
        self.op_notify(|| self.folder_service.move_folder(self.ctx.db(), id, parent_id))
    }
    pub fn add_literature_to_folder(&self, lit_id: &str, f_id: &str) -> Result<()> {
        debug!("MainApp: 添加文献到文件夹 lit={lit_id}, folder={f_id}");
        self.op_notify(|| {
            self.literature_service
                .add_literature_to_folder(self.ctx.db(), lit_id, f_id)
        })
    }

    pub fn remove_literature_from_folder(&self, lit_id: &str, f_id: &str) -> Result<()> {
        debug!("MainApp: 从文件夹移除文献 lit={lit_id}, folder={f_id}");
        self.op_notify(|| {
            self.literature_service
                .remove_literature_from_folder(self.ctx.db(), lit_id, f_id)
        })
    }
    pub fn restore_literature(&self, lit_id: &str, target: Option<&str>) -> Result<()> {
        debug!("MainApp: 恢复文献 lit={lit_id}, target={target:?}");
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
                    self.data_changed_notify(),
                    literature,
                ) {
                    Ok(()) => persisted_changes = true,
                    Err(err) => {
                        let restore_failures =
                            crate::library::LiteratureService::restore_renamed_paths(
                                &renamed_paths,
                            );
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
                            warn!("MainApp: 保存失败前已收集失败项: {failure:?}");
                        }
                        if persisted_changes {
                            self.notify_data_changed();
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
            self.notify_data_changed();
        }
        for failure in &summary.failures {
            warn!("MainApp: 批量重命名失败项: {failure:?}");
        }
        info!(
            "MainApp: 批量重命名完成，成功 {}, 跳过 {}, 失败 {}",
            summary.success,
            summary.skipped,
            summary.failures.len()
        );
        Ok(summary)
    }

    /// 删除指定的文献集合
    pub fn delete_selected_literatures(&self, ids: Vec<String>) -> Result<()> {
        debug!("MainApp: 删除选中文献集合 ({} 篇)", ids.len());
        self.batch_delete_literatures(&ids)
    }
}

#[cfg(test)]
mod batch_rename_entry_tests {
    use super::MainApp;
    use models::{
        constructors::{create_attachment, create_literature},
        local_state::AppUiState,
    };
    use std::{fs, sync::Arc};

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
        let file_path = app.file_manager.get_attachments_dir().join("old_ab12.pdf");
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
            .file_manager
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
