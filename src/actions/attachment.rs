use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Error, anyhow};
use gpui::{App, AsyncApp, PathPromptOptions};
use gpui_component::notification::NotificationType;
use i18n::{I18nKey, Language, t};
use log::error;
use services::app::MainApp;

use crate::ui::notification::show_notification;

/// 弹出文件选择框并在后台替换指定附件文件。
pub fn replace_attachment_file(
    app: Arc<MainApp>,
    att_id: String,
    cached_lit_data: Option<(String, bool, String)>,
    lang: Language,
    cx: &mut App,
) {
    let receiver = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(t(I18nKey::SelectNewFile, lang).into()),
    });

    super::spawn_detached(async move {
        if let Ok(Ok(Some(paths))) = receiver.await
            && let Some(path) = paths.first().cloned()
        {
            let result = (|| {
                let (lit_id, is_main, _) =
                    cached_lit_data.ok_or_else(|| anyhow!("Literature not found"))?;
                if is_main {
                    app.attachment_domain
                        .import_file_to_literature(&lit_id, &path, true)?;
                } else {
                    app.attachment_domain.delete_attachment_file(&att_id)?;
                    app.attachment_domain
                        .import_file_to_literature(&lit_id, &path, false)?;
                }
                Ok::<(), Error>(())
            })();

            if let Err(e) = result {
                error!("更换文件失败: {e}");
            }
        }
    });
}

/// 删除指定附件文件。
pub fn delete_attachment(app: &Arc<MainApp>, att_id: &str) {
    if let Err(e) = app.attachment_domain.delete_attachment_file(att_id) {
        error!("删除附件失败: {e}");
    }
}

/// 收集批注并弹出保存框导出带批注 PDF，完成后弹出结果通知。
pub fn export_annotated_pdf(
    app: Arc<MainApp>,
    lit_id: String,
    att_id: String,
    src_path: PathBuf,
    lang: Language,
    cx: &mut App,
) {
    let keys_to_try = [format!("{lit_id}::{att_id}"), att_id, lit_id];
    let mut valid_annotations = Vec::new();
    let mut seen_ids = HashSet::new();

    for key in &keys_to_try {
        if let Ok(anns) = app.ctx.db().load_annotations(key) {
            for a in anns {
                if !a.is_deleted && seen_ids.insert(a.id.clone()) {
                    valid_annotations.push(a);
                }
            }
        }
    }

    if valid_annotations.is_empty() {
        show_notification(
            NotificationType::Warning,
            t(I18nKey::ExportAnnotatedPdfNoAnnotations, lang),
            cx,
        );
        return;
    }

    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document")
        .to_string();
    let suggested_name = format!("{stem}_annotated.pdf");
    let dir = src_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));

    let receiver = cx.prompt_for_new_path(dir, Some(suggested_name.as_str()));

    cx.spawn(move |cx: &mut AsyncApp| {
        let cx = cx.clone();
        async move {
            if let Ok(Ok(Some(dest_path))) = receiver.await {
                let res = services::pdf::export_annotated_pdf(
                    &src_path,
                    &dest_path,
                    &valid_annotations,
                );
                let (notif_type, text) = match res {
                    Ok(()) => (
                        NotificationType::Success,
                        t(I18nKey::ExportAnnotatedPdfSuccess, lang).to_string(),
                    ),
                    Err(e) => (
                        NotificationType::Error,
                        format!("{}: {e}", t(I18nKey::ExportAnnotatedPdfFailed, lang)),
                    ),
                };
                cx.update(|app| {
                    show_notification(notif_type, text, app);
                });
            }
        }
    })
    .detach();
}
