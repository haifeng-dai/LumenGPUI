use anyhow::Result;
use database::Database;
use database::state::LocalStateManager;
use log::{debug, error, info, warn};
/// 数据库操作单例管理器
///
/// 负责协调持久化存储与内存数据的同步
use models::{Author, Literature, LiteratureNote, Publication, PublicationType};
use parser::normalize::author_identity_key;
use parser::normalize::sanitize_arxiv_identifiers;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use crate::analysis::CCFService;
use crate::utils::filename::{
    batch_attachment_prefix, generate_batch_attachment_filename_from_prefix,
};

pub struct LiteratureService;

fn resolve_author_ids(db: &Database, authors: &mut [Author]) -> Result<()> {
    if authors.is_empty() {
        return Ok(());
    }
    let existing = db.get_all_authors()?;
    let mut by_identity = HashMap::new();
    for author in existing {
        by_identity
            .entry(author_identity_key(&author))
            .or_insert(author);
    }
    for author in authors {
        let key = author_identity_key(author);
        if !key.is_empty()
            && let Some(existing) = by_identity.get(&key)
        {
            // Keep the persisted spelling and split. Matching metadata must not
            // silently rewrite an existing author row as a side effect.
            author.id.clone_from(&existing.id);
            author.first_name.clone_from(&existing.first_name);
            author.middle_name.clone_from(&existing.middle_name);
            author.last_name.clone_from(&existing.last_name);
        }
    }
    Ok(())
}

#[derive(Debug, Default)]
pub(crate) struct AttachmentRenameStats {
    pub(crate) success: usize,
    pub(crate) skipped: usize,
    pub(crate) failures: Vec<BatchRenameFailure>,
    pub(crate) renamed: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct BatchRenameFailure {
    pub attachment_id: String,
    pub kind: BatchRenameFailureKind,
}

#[derive(Debug)]
pub enum BatchRenameFailureKind {
    SourceNotRegularFile { path: String },
    SourceNameUnreadable,
    TargetExists { path: String },
    RenameFailed { error: String },
}

impl LiteratureService {
    pub(crate) fn rename_local_attachments(
        &self,
        lit: &mut Literature,
        template: &str,
        attachments_root: &Path,
    ) -> AttachmentRenameStats {
        let mut stats = AttachmentRenameStats::default();
        let lit_snapshot = lit.clone();
        let prefix = batch_attachment_prefix(&lit_snapshot, template);
        for att in &mut lit.attachments {
            let source_path = att.file_path.clone();
            let source = Path::new(&source_path);
            let failure = |kind: BatchRenameFailureKind,
                           reason: String,
                           stats: &mut AttachmentRenameStats| {
                error!("批量重命名附件失败: attachment={}, {reason}", att.id);
                stats.failures.push(BatchRenameFailure {
                    attachment_id: att.id.clone(),
                    kind,
                });
            };
            if !source.is_file() {
                failure(
                    BatchRenameFailureKind::SourceNotRegularFile {
                        path: att.file_path.clone(),
                    },
                    format!("源文件不存在或不是普通文件: {}", att.file_path),
                    &mut stats,
                );
                continue;
            }
            let Some(old_name) = source.file_name().and_then(|name| name.to_str()) else {
                failure(
                    BatchRenameFailureKind::SourceNameUnreadable,
                    "源文件名无法解析".to_string(),
                    &mut stats,
                );
                continue;
            };
            let extension = source
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("");
            let mut new_name = generate_batch_attachment_filename_from_prefix(
                &prefix,
                old_name,
                extension,
                att.is_main,
            );
            let mut target = attachments_root.join(&new_name);
            if target == source {
                stats.skipped += 1;
                continue;
            }
            if target.exists() {
                new_name = unique_attachment_filename(attachments_root, &new_name, &att.id);
                target = attachments_root.join(&new_name);
                if target.exists() {
                    failure(
                        BatchRenameFailureKind::TargetExists {
                            path: target.display().to_string(),
                        },
                        format!("目标文件已存在: {}", target.display()),
                        &mut stats,
                    );
                    continue;
                }
            }
            let old_filename = att.file_name.clone();
            if let Err(err) = fs::rename(source, &target) {
                failure(
                    BatchRenameFailureKind::RenameFailed {
                        error: err.to_string(),
                    },
                    format!("文件系统重命名失败: {err}"),
                    &mut stats,
                );
                continue;
            }
            att.file_name = new_name;
            att.file_path = target.to_string_lossy().to_string();
            att.is_dirty = true;
            stats.renamed.push((att.id.clone(), old_filename));
            stats.success += 1;

            if let Some(parent) = source.parent()
                && parent != attachments_root
                && parent.parent() == Some(attachments_root)
                && parent
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| uuid::Uuid::parse_str(name).is_ok())
            {
                let _ = fs::remove_dir(parent);
            }
        }
        stats
    }

    #[must_use]
    pub fn new() -> Self {
        debug!("文献服务: 初始化");
        Self
    }
}

fn unique_attachment_filename(root: &Path, filename: &str, attachment_id: &str) -> String {
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let previous_tail = crate::utils::filename::existing_random_tail(stem).unwrap_or_default();
    let stem = stem.strip_suffix(&previous_tail).unwrap_or(stem);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .unwrap_or_default();
    let seed = attachment_id.bytes().fold(0_u16, |value, byte| {
        value.wrapping_mul(31).wrapping_add(u16::from(byte))
    });
    for offset in 0..=u16::MAX {
        let suffix = seed.wrapping_add(offset);
        let candidate = format!("{stem}_{suffix:04x}{extension}");
        if !root.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{stem}_{attachment_id}{extension}")
}

#[cfg(test)]
mod attachment_rename_path_tests {
    use super::LiteratureService;
    use models::{
        LiteratureType,
        constructors::{create_attachment, create_literature},
    };
    use std::{fs, path::Path, sync::Arc};

    #[test]
    fn batch_rename_handles_root_and_literature_uuid_directories_in_place() {
        let temp_dir =
            std::env::temp_dir().join(format!("lumen-rename-paths-{}", uuid::Uuid::new_v4()));
        let attachments_dir = temp_dir.join("attachments");
        let literature_id = uuid::Uuid::new_v4().to_string();
        let nested_dir = attachments_dir.join(&literature_id);
        fs::create_dir_all(&nested_dir).unwrap();

        let root_file = attachments_dir.join("old_ab12.pdf");
        let nested_file = nested_dir.join("old_att_cd34.pdf");
        let occupied_target = attachments_dir.join("A Paper_ab12.pdf");
        fs::write(&root_file, b"root attachment").unwrap();
        fs::write(&nested_file, b"nested attachment").unwrap();
        fs::write(&occupied_target, b"preserve existing file").unwrap();

        let mut literature =
            create_literature(literature_id.clone(), "A Paper", LiteratureType::Article);
        let mut root_attachment = create_attachment(
            "root-attachment".into(),
            literature_id.clone(),
            root_file.to_string_lossy().into_owned(),
            "old_ab12.pdf".into(),
            15,
        );
        root_attachment.is_main = true;
        literature.attachments.push(root_attachment);
        literature.attachments.push(create_attachment(
            "nested-attachment".into(),
            literature_id,
            nested_file.to_string_lossy().into_owned(),
            "old_att_cd34.pdf".into(),
            18,
        ));

        let service = LiteratureService::new();
        let stats = service.rename_local_attachments(&mut literature, "{title}", &attachments_dir);
        assert_eq!(stats.success, 2);
        assert_eq!(stats.skipped, 0);
        assert!(stats.failures.is_empty());

        let root_renamed = Path::new(&literature.attachments[0].file_path).to_path_buf();
        let nested_renamed = attachments_dir.join("A Paper_att_cd34.pdf");
        assert!(root_renamed.is_file());
        assert_ne!(root_renamed, occupied_target);
        assert_eq!(
            fs::read(&occupied_target).unwrap(),
            b"preserve existing file"
        );
        assert!(nested_renamed.is_file());
        assert!(!root_file.exists());
        assert!(!nested_file.exists());
        assert!(!nested_dir.exists());
        assert_eq!(
            Path::new(&literature.attachments[0].file_path),
            root_renamed
        );
        assert_eq!(
            Path::new(&literature.attachments[1].file_path),
            nested_renamed
        );

        let db = Arc::new(database::Database::new(":memory:").unwrap());
        service
            .save_literature(db.clone(), Arc::new(|| {}), literature.clone())
            .unwrap();
        let persisted = db.get_literature(&literature.id).unwrap().unwrap();
        assert_eq!(
            persisted.attachments[0].file_path,
            root_renamed.to_string_lossy()
        );
        assert_eq!(
            persisted.attachments[1].file_path,
            nested_renamed.to_string_lossy()
        );

        let second_pass =
            service.rename_local_attachments(&mut literature, "{title}", &attachments_dir);
        assert_eq!(second_pass.success, 0, "renamed={:?}", second_pass.renamed);
        assert_eq!(second_pass.skipped, 2);
        assert!(second_pass.failures.is_empty());

        fs::remove_dir_all(temp_dir).unwrap();
    }
}

impl Default for LiteratureService {
    fn default() -> Self {
        Self::new()
    }
}

/// 若期刊的 abbreviation 缺失或为空，自动用词表计算并填充。
fn fill_publication_abbreviation(pub_info: &mut Publication) {
    if pub_info.publication_type == PublicationType::Journal
        && pub_info
            .abbreviation
            .as_deref()
            .is_none_or(|a| a.trim().is_empty())
    {
        pub_info.abbreviation = Some(parser::abbreviate_journal_name(&pub_info.name));
    }
}

impl LiteratureService {
    /// 寻找重复文献
    pub fn find_duplicates(&self, db: &Database) -> Vec<Vec<Literature>> {
        let candidates = match db.get_duplicate_candidates() {
            Ok(candidates) => candidates,
            Err(error) => {
                error!("读取查重候选文献失败: {error}");
                return Vec::new();
            }
        };
        let groups = super::duplicate_detection::find_duplicate_groups(&candidates);
        info!(
            "查重扫描 {} 篇文献，发现 {} 组",
            candidates.len(),
            groups.len()
        );

        groups
            .into_iter()
            .filter_map(|ids| {
                let literatures = ids
                    .iter()
                    .filter_map(|id| match db.get_literature(id) {
                        Ok(Some(literature)) => Some(literature),
                        Ok(None) => None,
                        Err(error) => {
                            warn!("加载查重结果文献失败 id={id}: {error}");
                            None
                        }
                    })
                    .collect::<Vec<_>>();
                (literatures.len() > 1).then_some(literatures)
            })
            .collect()
    }

    pub fn save_literature(
        &self,
        db: Arc<Database>,
        _notify: Arc<dyn Fn() + Send + Sync>,
        mut lit: Literature,
    ) -> Result<()> {
        sanitize_arxiv_identifiers(&mut lit);
        resolve_author_ids(&db, &mut lit.authors)?;
        if let Some(ref mut pub_info) = lit.publication {
            fill_publication_abbreviation(pub_info);
        }
        // 自动补充 CCF 分级信息 (如果缺失)
        let mut new_ccf_rank = None;
        let mut pub_name_for_update = None;

        if let Some(ref mut pub_info) = lit.publication
            && pub_info.ccf_rank.is_none()
            && let Some(rank) = CCFService::new().get_rank(&pub_info.name)
        {
            info!("CCF: 自动识别文献 '{}' 的分级: {}", pub_info.name, rank);
            pub_info.ccf_rank = Some(rank.clone());
            new_ccf_rank = Some(rank);
            pub_name_for_update = Some(pub_info.name.clone());
        }

        info!(
            "数据库管理: 正在保存文献: '{}' (ID: {}, 附件数: {})",
            lit.title,
            lit.id,
            lit.attachments.len()
        );

        let was_new = db.get_literature(&lit.id)?.is_none();
        debug!(
            "保存文献: '{}' 为{}记录",
            lit.title,
            if was_new { "新" } else { "已有" }
        );
        let old_pub_name = if !was_new {
            db.get_literature(&lit.id)?
                .and_then(|l| l.publication.map(|p| p.name))
        } else {
            None
        };

        db.insert_literature(&lit)
            .inspect_err(|e| error!("数据库管理: 保存文献到数据库失败: {e}"))?;

        // --- 批量更新同名期刊的 CCF 分级 ---
        if let (Some(rank), Some(pub_name)) = (new_ccf_rank, pub_name_for_update) {
            let all_lits = db.get_all_literatures()?;
            let mut updates = Vec::new();
            for mut other_lit in all_lits {
                if other_lit.id == lit.id {
                    continue;
                }
                if let Some(ref mut other_pub) = other_lit.publication
                    && other_pub.name == pub_name
                    && other_pub.ccf_rank.as_ref() != Some(&rank)
                {
                    other_pub.ccf_rank = Some(rank.clone());
                    updates.push(other_lit);
                }
            }
            if !updates.is_empty() {
                info!(
                    "CCF: 检测到同名期刊 '{pub_name}'，正在批量更新 {} 篇文献的 CCF 分级为 '{rank}'",
                    updates.len()
                );
                for updated_lit in updates {
                    if let Err(e) = db.insert_literature(&updated_lit) {
                        error!("CCF: 批量更新文献[{}]失败: {}", updated_lit.id, e);
                    }
                }
            }
        }

        // 重新从数据库加载以获取规范化后的作者 ID 等信息
        let reloaded_lit = db
            .get_literature(&lit.id)?
            .ok_or_else(|| anyhow::anyhow!("保存后无法重新获取文献记录 (ID: {})", lit.id))?;

        let name_changed = if !was_new {
            let new_name = reloaded_lit.publication.as_ref().map(|p| p.name.as_str());
            old_pub_name.as_deref() != new_name
        } else {
            false
        };
        if name_changed {
            info!("文献服务: 检测到刊名变化，将触发分级查询");
        }

        debug!("保存文献流程完成 (ID: {})", lit.id);
        Ok(())
    }

    /// 更新文献详细信息（包含智能重命名和云端清理逻辑）
    pub fn update_literature_details(
        &self,
        db: Arc<Database>,
        notify: Arc<dyn Fn() + Send + Sync>,
        filename_template: &str,
        attachments_root: &Path,
        mut lit: Literature,
    ) -> Result<Vec<(String, String)>> {
        sanitize_arxiv_identifiers(&mut lit);
        let lit_id = lit.id.clone();
        info!("更新文献[{lit_id}]: {}", lit.title);

        // --- 智能重命名逻辑 ---
        let rename_stats =
            self.rename_local_attachments(&mut lit, filename_template, attachments_root);
        debug!(
            "更新文献详情: 成功 {}, 跳过 {}, 失败 {}",
            rename_stats.success,
            rename_stats.skipped,
            rename_stats.failures.len()
        );

        // 更新版本和时间
        lit.version += 1;
        lit.updated_at = chrono::Local::now().timestamp();

        self.save_literature(db, notify, lit)?;

        info!("文献详细信息更新流程完成 (ID: {lit_id})");
        Ok(rename_stats.renamed)
    }

    pub fn update_literature_reading_status(
        &self,
        db: &Database,
        id: &str,
        status: models::ReadingStatus,
    ) -> Result<()> {
        info!("数据库管理: 正在更新文献阅读状态 (ID: {id}, status: {status:?})");
        db.update_reading_status(id, status)
            .inspect_err(|e| error!("数据库管理: 更新阅读状态失败: {e}"))?;
        Ok(())
    }

    pub fn delete_literature(
        &self,
        db: &Database,
        local_state_manager: &LocalStateManager,
        trash_file: impl Fn(&str) -> std::io::Result<()>,
        id: &str,
    ) -> Result<()> {
        info!("数据库管理: 准备删除文献 (ID: {id})");

        // 1. 获取文献附件并移入系统回收站
        if let Ok(Some(lit)) = db.get_literature(id) {
            info!(
                "数据库管理: 正在清理文献 '{}' 的 {} 个附件",
                lit.title,
                lit.attachments.len()
            );
            for att in &lit.attachments {
                if let Err(e) = trash_file(&att.file_path) {
                    warn!("文件系统: 移入回收站失败 [{}]: {e}", att.file_path);
                }
            }
        } else {
            warn!("数据库管理: 未找到待删除文献 (ID: {id})");
        }

        // 2. 清理关联的 AI 对话
        if let Err(e) = local_state_manager.delete_chat_sessions_for_literature(id) {
            warn!("本地状态管理: 清理文献的对话记录失败: {e}");
        }

        // 3. 删除数据库记录
        db.delete_literature(id)
            .inspect_err(|e| error!("数据库管理: 删除数据库记录失败: {e}"))?;
        info!("数据库管理: 数据库记录已删除 (ID: {id})");
        Ok(())
    }

    // --- Relationship Operations ---

    pub fn set_literature_authors(
        &self,
        db: &Database,
        literature_id: &str,
        mut authors: Vec<Author>,
    ) -> Result<()> {
        resolve_author_ids(db, &mut authors)?;
        info!(
            "数据库管理: 正在更新文献作者关联 (文献ID: {}, 作者数: {})",
            literature_id,
            authors.len()
        );
        db.set_literature_authors(literature_id, &authors)
            .inspect_err(|e| error!("数据库管理: 更新文献作者关联失败: {e}"))?;
        Ok(())
    }

    pub fn add_literature_to_folder(
        &self,
        db: &Database,
        literature_id: &str,
        folder_id: &str,
    ) -> Result<()> {
        info!("数据库: 开始添加文献[{literature_id}]到文件夹[{folder_id}]");
        let mut folder_ids = db
            .get_folders_for_literature(literature_id)
            .unwrap_or_default();

        if folder_ids.iter().any(|s| s == folder_id) {
            info!("数据库: 文献[{literature_id}]已在文件夹[{folder_id}]中，无需重复添加");
        } else {
            folder_ids.push(folder_id.to_string());
            db.set_literature_folders(literature_id, &folder_ids)
                .inspect_err(|e| error!("数据库: 保存文件夹关系失败: {e}"))?;
            info!("数据库: 文件夹关系已保存到数据库");
        }
        Ok(())
    }

    pub fn remove_literature_from_folder(
        &self,
        db: &Database,
        literature_id: &str,
        folder_id: &str,
    ) -> Result<()> {
        info!("数据库: 开始从文件夹[{folder_id}]移除文献[{literature_id}]");
        let mut folder_ids = db
            .get_folders_for_literature(literature_id)
            .unwrap_or_default();

        if folder_ids.iter().any(|s| s == folder_id) {
            folder_ids.retain(|id| id != folder_id);
            db.set_literature_folders(literature_id, &folder_ids)
                .inspect_err(|e| error!("数据库: 移除文件夹关系失败: {e}"))?;
            info!("数据库: 文件夹关系已从数据库移除");
        } else {
            info!("数据库: 文献[{literature_id}]不在文件夹[{folder_id}]中，无需移除");
        }
        Ok(())
    }

    pub fn set_literature_folders(
        &self,
        db: &Database,
        literature_id: &str,
        folder_ids: Vec<String>,
    ) -> Result<()> {
        info!(
            "数据库管理: 正在更新文献文件夹关联 (文献ID: {}, 文件夹数: {})",
            literature_id,
            folder_ids.len()
        );
        db.set_literature_folders(literature_id, &folder_ids)
            .inspect_err(|e| error!("数据库管理: 保存文献文件夹关联失败: {e}"))?;
        Ok(())
    }

    pub fn set_literature_tags(
        &self,
        db: &Database,
        notify: impl Fn(),
        literature_id: &str,
        tags: Vec<String>,
    ) -> Result<()> {
        info!(
            "数据库管理: 正在更新文献标签关联 (文献ID: {}, 标签数: {})",
            literature_id,
            tags.len()
        );
        db.set_literature_tags(literature_id, &tags)
            .inspect_err(|e| error!("数据库管理: 保存文献标签关联失败: {e}"))?;
        notify();
        Ok(())
    }

    // ── 笔记 ────────────────────────────────────────────

    pub fn list_notes(&self, db: &Database, literature_id: &str) -> Vec<LiteratureNote> {
        db.list_notes(literature_id).unwrap_or_default()
    }

    pub fn create_note(&self, db: &Database, literature_id: &str, title: &str) -> Option<String> {
        db.create_note(literature_id, title).ok()
    }

    pub fn update_note(
        &self,
        db: &Database,
        note_id: &str,
        title: Option<&str>,
        content: Option<&str>,
    ) -> bool {
        db.update_note(note_id, title, content).unwrap_or(false)
    }

    pub fn delete_note(&self, db: &Database, note_id: &str) -> bool {
        db.delete_note(note_id).unwrap_or(false)
    }
}
