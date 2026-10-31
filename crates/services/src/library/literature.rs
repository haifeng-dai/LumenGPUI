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

fn resolve_author_ids(
    db: &Database,
    authors: &mut [Author],
    preserve_bibtex_names: bool,
) -> Result<()> {
    if authors.is_empty() {
        return Ok(());
    }
    let existing = db.get_all_authors()?;
    if preserve_bibtex_names {
        for author in authors {
            if let Some(existing) = existing.iter().find(|candidate| {
                candidate.first_name == author.first_name
                    && candidate.middle_name == author.middle_name
                    && candidate.last_name == author.last_name
            }) {
                author.id.clone_from(&existing.id);
            }
        }
        return Ok(());
    }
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

fn invalidate_changed_bibtex_expressions(previous: &Literature, current: &mut Literature) {
    let mut changed_extra = Vec::new();
    let author_identity = |item: &Literature| {
        item.bibtex_data
            .as_ref()
            .and_then(|data| data.source.as_ref())
            .and_then(|source| source.author_identity.clone())
    };
    let previous_author_identity = author_identity(previous);
    let current_author_identity = author_identity(current);
    let selected_author_source = current_author_identity
        .as_ref()
        .is_some_and(|identity| identity.valid)
        && previous_author_identity != current_author_identity;
    if let (Some(old), Some(new)) = (previous.bibtex_data.as_ref(), current.bibtex_data.as_ref()) {
        for key in old.fields.keys().chain(new.fields.keys()) {
            if old.fields.get(key) != new.fields.get(key) {
                changed_extra.push(key.clone());
            }
        }
        for key in old.unknown_fields.keys().chain(new.unknown_fields.keys()) {
            if old.unknown_fields.get(key) != new.unknown_fields.get(key) {
                changed_extra.push(key.clone());
            }
        }
        if old.editors != new.editors {
            changed_extra.push("editor".into());
        }
    }
    let Some(data) = current.bibtex_data.as_mut() else {
        return;
    };
    let Some(source) = data.source.as_mut() else {
        return;
    };
    for key in changed_extra {
        source.invalidate(&key);
    }
    for (field, changed) in [
        ("title", previous.title != current.title),
        ("year", previous.year != current.year),
        ("month", previous.month != current.month),
        ("day", previous.day != current.day),
        ("volume", previous.volume != current.volume),
        ("number", previous.issue != current.issue),
        ("pages", previous.pages != current.pages),
        ("doi", previous.doi != current.doi),
        ("eprint", previous.arxiv_id != current.arxiv_id),
        ("arxiv_id", previous.arxiv_id != current.arxiv_id),
        ("url", previous.url != current.url),
        ("abstract", previous.abstract_text != current.abstract_text),
        (
            "author",
            previous.authors != current.authors && !selected_author_source,
        ),
        (
            "booktitle",
            previous.publication.as_ref().map(|p| &p.name)
                != current.publication.as_ref().map(|p| &p.name),
        ),
        (
            "journal",
            previous.publication.as_ref().map(|p| &p.name)
                != current.publication.as_ref().map(|p| &p.name),
        ),
    ] {
        if changed {
            source.invalidate(field);
        }
    }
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
    pub(crate) fn restore_renamed_paths(paths: &[(String, String)]) -> Vec<String> {
        let mut failures = Vec::new();
        for (original, renamed) in paths.iter().rev() {
            let original = Path::new(original);
            let renamed = Path::new(renamed);
            let restore = (|| -> std::io::Result<()> {
                if let Some(parent) = original
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                {
                    fs::create_dir_all(parent)?;
                }
                fs::hard_link(renamed, original)?;
                fs::remove_file(renamed)
            })();
            if let Err(error) = restore {
                failures.push(format!(
                    "{} -> {}: {}",
                    renamed.display(),
                    original.display(),
                    error
                ));
            }
        }
        failures
    }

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

impl Default for LiteratureService {
    fn default() -> Self {
        Self::new()
    }
}

/// 为没有手动缩写的期刊和会议生成引用格式缩写。
fn fill_publication_abbreviation(pub_info: &mut Publication) {
    if matches!(
        pub_info.publication_type,
        PublicationType::Journal | PublicationType::Conference
    ) && pub_info
        .abbreviation
        .as_deref()
        .is_none_or(|a| a.trim().is_empty())
    {
        pub_info.abbreviation = Some(parser::abbreviate_journal_name(&pub_info.name));
    }
}

#[cfg(test)]
mod publication_abbreviation_tests {
    use super::fill_publication_abbreviation;
    use models::{PublicationType, constructors::create_publication};

    #[test]
    fn fills_journal_and_conference_but_keeps_manual_value() {
        for kind in [PublicationType::Journal, PublicationType::Conference] {
            let mut publication = create_publication("International Conference on Testing", kind);
            fill_publication_abbreviation(&mut publication);
            assert_eq!(
                publication.abbreviation.as_deref(),
                Some("Int. Conf. Testing")
            );
            publication.abbreviation = Some("Custom".into());
            fill_publication_abbreviation(&mut publication);
            assert_eq!(publication.abbreviation.as_deref(), Some("Custom"));
        }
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
        let previous = db.get_literature(&lit.id)?;
        if lit.bibtex_data.is_none() {
            if let Some(old) = previous.as_ref() {
                lit.bibtex_data = old.bibtex_data.clone();
                if old.literature_type != lit.literature_type
                    && let Some(data) = lit.bibtex_data.as_mut()
                {
                    let replacement =
                        models::BibtexData::from_legacy_type(lit.literature_type.as_str());
                    data.entry_type = replacement.entry_type;
                    data.legacy_type = replacement.legacy_type;
                    data.type_certainty = replacement.type_certainty;
                }
            } else {
                let mut data = models::BibtexData::from_legacy_type(lit.literature_type.as_str());
                if let Some(publisher) = lit
                    .publication
                    .as_ref()
                    .and_then(|publication| publication.publisher.as_ref())
                    && !publisher.trim().is_empty()
                {
                    data.fields.insert("publisher".into(), publisher.clone());
                }
                lit.bibtex_data = Some(data);
            }
        }
        let preserve_bibtex_names = lit
            .bibtex_data
            .as_ref()
            .and_then(|data| data.source.as_ref())
            .and_then(|source| source.author_identity.as_ref())
            .is_some_and(|identity| identity.valid);
        resolve_author_ids(&db, &mut lit.authors, preserve_bibtex_names)?;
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

        if let Some(previous) = previous.as_ref() {
            invalidate_changed_bibtex_expressions(previous, &mut lit);
        }
        let was_new = previous.is_none();
        debug!(
            "保存文献: '{}' 为{}记录",
            lit.title,
            if was_new { "新" } else { "已有" }
        );
        let old_pub_name = if !was_new {
            previous
                .as_ref()
                .and_then(|l| l.publication.as_ref().map(|p| p.name.clone()))
        } else {
            None
        };

        db.insert_literature(&lit)
            .inspect_err(|e| error!("数据库管理: 保存文献到数据库失败: {e}"))?;

        // --- 批量更新同名期刊的 CCF 分级 ---
        if let (Some(rank), Some(pub_name)) = (new_ccf_rank, pub_name_for_update)
            && let Ok(all_lits) = db.get_all_literatures().inspect_err(|error| {
                warn!("CCF: 文献已保存，但读取其他文献失败: {error}");
            })
        {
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

        let name_changed = if !was_new {
            let new_name = lit.publication.as_ref().map(|p| p.name.as_str());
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

        // A malformed or newer BibTeX record cannot be saved safely. Detect
        // that before attachment renaming changes files on disk.
        let current = db
            .get_literature(&lit_id)?
            .ok_or_else(|| anyhow::anyhow!("literature no longer exists"))?;
        if current.is_deleted {
            anyhow::bail!("literature has been deleted");
        }
        if current.version != lit.version {
            anyhow::bail!("literature changed since it was loaded");
        }

        // --- 智能重命名逻辑 ---
        let original_paths: HashMap<_, _> = lit
            .attachments
            .iter()
            .map(|attachment| (attachment.id.clone(), attachment.file_path.clone()))
            .collect();
        let rename_stats =
            self.rename_local_attachments(&mut lit, filename_template, attachments_root);
        debug!(
            "更新文献详情: 成功 {}, 跳过 {}, 失败 {}",
            rename_stats.success,
            rename_stats.skipped,
            rename_stats.failures.len()
        );

        // 版本由数据库在条件写入时递增。
        lit.updated_at = chrono::Local::now().timestamp();

        let renamed_paths: Vec<_> = rename_stats
            .renamed
            .iter()
            .filter_map(|(id, _)| {
                let original = original_paths.get(id)?;
                let current = lit
                    .attachments
                    .iter()
                    .find(|attachment| &attachment.id == id)?;
                Some((original.clone(), current.file_path.clone()))
            })
            .collect();
        if let Err(error) = self.save_literature(db, notify, lit) {
            let failures = Self::restore_renamed_paths(&renamed_paths);
            if !failures.is_empty() {
                anyhow::bail!(
                    "{error:#}; attachment restore failed: {}",
                    failures.join("; ")
                );
            }
            return Err(error);
        }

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
        resolve_author_ids(db, &mut authors, false)?;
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

#[cfg(test)]
mod attachment_rename_path_tests {
    use super::LiteratureService;
    use models::{
        LiteratureType,
        constructors::{create_attachment, create_literature},
    };
    use std::{fs, path::Path, sync::Arc};

    #[test]
    fn detail_save_failure_restores_renamed_attachment() {
        let root =
            std::env::temp_dir().join(format!("lumen-detail-rollback-{}", uuid::Uuid::new_v4()));
        let attachment_dir = root.join("attachments");
        fs::create_dir_all(&attachment_dir).unwrap();
        let original = attachment_dir.join("old.pdf");
        fs::write(&original, b"pdf contents").unwrap();
        let db_path = root.join("library.sqlite");
        let db = Arc::new(database::Database::new(&db_path).unwrap());
        let mut item = create_literature("work", "Old", LiteratureType::Article);
        let mut attachment = create_attachment(
            "att".into(),
            "work".into(),
            original.to_string_lossy().into_owned(),
            "old.pdf".into(),
            12,
        );
        attachment.is_main = true;
        item.attachments.push(attachment);
        db.insert_literature(&item).unwrap();
        let mut edited = db.get_literature("work").unwrap().unwrap();
        edited.title = "New".into();
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch("CREATE TRIGGER deny_literature_update BEFORE UPDATE ON literatures BEGIN SELECT RAISE(ABORT, 'injected save failure'); END;").unwrap();
        let service = LiteratureService::new();
        assert!(
            service
                .update_literature_details(
                    db.clone(),
                    Arc::new(|| {}),
                    "{title}",
                    &attachment_dir,
                    edited
                )
                .is_err()
        );
        assert_eq!(fs::read(&original).unwrap(), b"pdf contents");
        assert_eq!(fs::read_dir(&attachment_dir).unwrap().count(), 1);
        let saved = db.get_literature("work").unwrap().unwrap();
        assert_eq!(saved.title, "Old");
        assert_eq!(Path::new(&saved.attachments[0].file_path), original);
        drop(conn);
        drop(db);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_renamed_paths_preserves_existing_files() {
        let root = std::env::temp_dir().join(format!("lumen-restore-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let original = root.join("nested").join("original.pdf");
        let renamed = root.join("renamed.pdf");
        fs::write(&renamed, b"attachment").unwrap();
        let paths = vec![(
            original.to_string_lossy().into_owned(),
            renamed.to_string_lossy().into_owned(),
        )];
        assert!(LiteratureService::restore_renamed_paths(&paths).is_empty());
        assert_eq!(fs::read(&original).unwrap(), b"attachment");
        assert!(!renamed.exists());
        fs::write(&renamed, b"other").unwrap();
        let failures = LiteratureService::restore_renamed_paths(&paths);
        assert_eq!(failures.len(), 1);
        assert_eq!(fs::read(&original).unwrap(), b"attachment");
        assert_eq!(fs::read(&renamed).unwrap(), b"other");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn saves_preserve_bibtex_data_and_invalidate_only_changed_expression() {
        let db = Arc::new(database::Database::new(":memory:").unwrap());
        let service = LiteratureService::new();
        let mut item = create_literature("work", "Original", LiteratureType::Article);
        let mut data = models::BibtexData::from_legacy_type("article");
        data.editors.push(models::BibtexEditor::Organization {
            name: "Institute".into(),
            source: None,
        });
        let expression = |value: &str| models::BibtexExpression {
            expression: value.into(),
            value_fingerprint: value.into(),
            valid: true,
            dependencies: Vec::new(),
        };
        let mut source = models::BibtexSource::default();
        source
            .expressions
            .insert("TITLE".into(), expression("Original"));
        source.expressions.insert("note".into(), expression("Note"));
        data.source = Some(source);
        data.fields.insert("note".into(), "Note".into());
        item.bibtex_data = Some(data);
        service
            .save_literature(db.clone(), Arc::new(|| {}), item)
            .unwrap();
        let mut saved = db.get_literature("work").unwrap().unwrap();
        saved.title = "Edited".into();
        service
            .save_literature(db.clone(), Arc::new(|| {}), saved)
            .unwrap();
        let mut saved = db.get_literature("work").unwrap().unwrap();
        let data = saved.bibtex_data.as_ref().unwrap();
        assert_eq!(data.editors.len(), 1);
        let source = data.source.as_ref().unwrap();
        assert!(!source.expressions["TITLE"].valid);
        assert!(source.expressions["note"].valid);
        saved.attachments.push(create_attachment(
            "att".into(),
            "work".into(),
            "/tmp/isolated.pdf".into(),
            "isolated.pdf".into(),
            0,
        ));
        service
            .save_literature(db.clone(), Arc::new(|| {}), saved.clone())
            .unwrap();
        let reloaded = db.get_literature("work").unwrap().unwrap();
        assert_eq!(reloaded.bibtex_data, saved.bibtex_data);
        assert_eq!(reloaded.attachments.len(), 1);
    }

    #[test]
    fn save_keeps_bibtex_doi_and_arxiv_url_as_separate_fields() {
        let db = Arc::new(database::Database::new(":memory:").unwrap());
        let mut item = create_literature("work", "A preprint", LiteratureType::Preprint);
        item.doi = Some("10.48550/arXiv.2401.01234".into());
        item.url = Some("https://arxiv.org/abs/2401.01234".into());
        item.arxiv_id = Some("2401.01234".into());
        let mut data = models::BibtexData::from_legacy_type("preprint");
        data.source = Some(models::BibtexSource::default());
        item.bibtex_data = Some(data);

        LiteratureService::new()
            .save_literature(db.clone(), Arc::new(|| {}), item)
            .unwrap();

        let saved = db.get_literature("work").unwrap().unwrap();
        assert_eq!(saved.doi.as_deref(), Some("10.48550/arXiv.2401.01234"));
        assert_eq!(
            saved.url.as_deref(),
            Some("https://arxiv.org/abs/2401.01234")
        );
        assert_eq!(saved.arxiv_id.as_deref(), Some("2401.01234"));
    }

    #[test]
    fn bibtex_institutional_author_is_not_reused_as_a_person_with_same_display_name() {
        use parser::export::{BibTeXExporter, Exporter};
        let db = Arc::new(database::Database::new(":memory:").unwrap());
        let mut person = create_literature("person", "Existing", LiteratureType::Article);
        person
            .authors
            .push(models::create_author("Society", "Test Research"));
        db.insert_literature(&person).unwrap();
        let item = parser::BibTeXParser::parse(
            "@article{k,title={Paper},author={{Test Research Society}}}",
        )
        .unwrap()
        .remove(0);
        LiteratureService::new()
            .save_literature(db.clone(), Arc::new(|| {}), item.clone())
            .unwrap();
        let saved = db.get_literature(&item.id).unwrap().unwrap();
        assert_eq!(saved.authors[0].last_name, "Test Research Society");
        assert!(saved.authors[0].first_name.is_empty());
        assert!(
            BibTeXExporter
                .export_to_string(&[saved], false)
                .unwrap()
                .contains("author = {{Test Research Society}}")
        );
    }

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
