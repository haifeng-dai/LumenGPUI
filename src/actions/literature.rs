use std::collections::HashSet;
use std::sync::Arc;

use gpui::{App, ClipboardItem};
use gpui_component::notification::NotificationType;
use i18n::{I18nKey, Language, t};
use log::{error, info};
use models::Literature;
use services::app::{LiteratureMergeFailure, LiteratureMergeStage, MainApp};
use services::citation_export::CitationFormat;

use crate::ui::notification::show_notification;

/// 按指定格式生成选中文献的引用文本，写入剪切板并弹出提示通知。
pub fn copy_citation(
    app: &Arc<MainApp>,
    ids: &HashSet<String>,
    format: CitationFormat,
    lang: Language,
    cx: &mut App,
) {
    let id_list: Vec<String> = ids.iter().cloned().collect();
    match app
        .citation_export_service
        .export_literatures(&id_list, format)
    {
        Ok(text) if !text.trim().is_empty() => {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            show_notification(
                NotificationType::Success,
                t(I18nKey::CopiedToClipboard, lang),
                cx,
            );
        }
        Ok(_) => show_notification(
            NotificationType::Error,
            t(I18nKey::NoLiteratureSelectedForCitation, lang),
            cx,
        ),
        Err(e) => show_notification(
            NotificationType::Error,
            format!("{}: {e}", t(I18nKey::CitationError, lang)),
            cx,
        ),
    }
}

/// 确认添加新文献：落库、选中新条目，并在当前选中自定义文件夹时自动归入。
pub fn confirm_add_literature(app: &Arc<MainApp>, lit: Literature, cx: &mut App) {
    let title = lit.title.clone();
    let lit_id = lit.id.clone();
    info!("业务: 用户确认添加新文献: {title}");

    match app.literature_domain.add_literature(lit) {
        Ok(()) => {
            info!("成功添加文献: {title}");
            crate::app_state::ui::UiState::update(cx, |state| {
                state.selected_literature_ids.clear();
                state.selected_literature_ids.insert(lit_id.clone());
            });
            let selected_folder = cx
                .global::<crate::app_state::ui::UiState>()
                .selected_folder_id
                .clone();
            if let Some(ref folder_id) = selected_folder
                && !models::ids::SYSTEM_FOLDERS.contains(&folder_id.as_str())
            {
                info!("业务: 自动将新文献[{lit_id}]加入当前选中文件夹[{folder_id}]");
                if let Err(e) = app
                    .literature_domain
                    .add_literature_to_folder(&lit_id, folder_id)
                {
                    error!("自动关联文件夹失败: {e}");
                }
            }
        }
        Err(e) => {
            error!("添加文献失败: {e}");
            show_notification(NotificationType::Error, format!("添加文献失败: {e}"), cx);
        }
    }
}

/// 确认编辑已有文献。
pub fn confirm_edit_literature(app: &Arc<MainApp>, lit: Literature) {
    info!("业务: 用户确认更新文献: {} (ID: {})", lit.title, lit.id);
    if let Err(e) = app.literature_domain.update_literature(lit.clone()) {
        error!("更新文献失败: {e}");
    } else {
        info!("成功更新文献: {}", lit.title);
    }
}

pub fn smart_delete_literature(app: &Arc<MainApp>, id: &str, selected_ids: &HashSet<String>) {
    if let Err(e) = app
        .literature_domain
        .smart_delete_literature(id, selected_ids)
    {
        error!("删除文献失败: {e}");
    }
}

pub fn smart_add_literatures_to_folder(
    app: &Arc<MainApp>,
    id: &str,
    folder_id: &str,
    selected_ids: &HashSet<String>,
) {
    if let Err(e) =
        app.literature_domain
            .smart_add_literatures_to_folder(id, folder_id, selected_ids)
    {
        error!("添加文献到文件夹失败: {e}");
    }
}

pub fn smart_remove_literatures_from_folder(
    app: &Arc<MainApp>,
    id: &str,
    folder_id: &str,
    selected_ids: &HashSet<String>,
) {
    if let Err(e) =
        app.literature_domain
            .smart_remove_literatures_from_folder(id, folder_id, selected_ids)
    {
        error!("从文件夹移除文献失败: {e}");
    }
}

pub fn smart_restore_literatures(
    app: &Arc<MainApp>,
    id: &str,
    folder_id: Option<&str>,
    selected_ids: &HashSet<String>,
) {
    if let Err(e) = app
        .literature_domain
        .smart_restore_literatures(id, folder_id, selected_ids)
    {
        error!("恢复文献失败: {e}");
    }
}

/// 在后台阻塞线程池中扫描重复文献分组。
pub async fn scan_duplicates(app: Arc<MainApp>) -> Vec<Vec<Literature>> {
    super::run_blocking(move || app.duplicate_review_domain.find_duplicates())
        .await
        .unwrap_or_else(|error| {
            error!("Duplicate scan task failed: {error}");
            Vec::new()
        })
}

/// 在后台阻塞线程池中执行重复文献合并事务。
pub async fn merge_duplicate(
    app: Arc<MainApp>,
    master: Literature,
    source: Literature,
    merged: Literature,
    keep: HashSet<String>,
) -> Result<Literature, LiteratureMergeFailure> {
    super::run_blocking(move || {
        app.duplicate_review_domain
            .merge_duplicate_literature(&master, &source, merged, &keep)
    })
    .await
    .unwrap_or_else(|error| {
        error!("Duplicate merge task interrupted: {error}");
        Err(LiteratureMergeFailure {
            stage: LiteratureMergeStage::Interrupted,
            may_have_changes: true,
        })
    })
}
