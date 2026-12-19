use crate::ui::notification::show_notification;
use crate::ui::views::PdfWindowController;
use gpui::prelude::*;
use gpui::{AppContext, Bounds, WindowBounds, WindowKind, WindowOptions, px, size};
use gpui_component::{Root, TitleBar, notification::NotificationType};
use i18n::{I18nKey, t, tf};
use log::{error, info};
use models::Literature;
use services::notify::AttachmentOpenNotice;
use services::sync::attachments::{
    AttachmentSyncIssue, PrepareAttachmentErrorKind, classify_prepare_attachment_error,
};
use std::path::PathBuf;
use std::sync::Arc;

/// 将附件打开上行通知映射为 `(Toast 严重级别, i18n key)`。
///
/// 纯函数、不依赖 GPUI 窗口；内置 PDF 与外部打开两个入口共用，保证类型、
/// 严重级别与文案一致（§ PLAN 3.3）。映射本身不携带运行时标识或路径。
pub fn attachment_open_notice_kind(notice: AttachmentOpenNotice) -> (NotificationType, I18nKey) {
    match notice {
        AttachmentOpenNotice::Issue(AttachmentSyncIssue::FileConflict) => (
            NotificationType::Warning,
            I18nKey::AttachmentFileConflictNotice,
        ),
        AttachmentOpenNotice::Issue(AttachmentSyncIssue::UnknownDivergence) => (
            NotificationType::Warning,
            I18nKey::AttachmentUnknownDivergenceNotice,
        ),
        AttachmentOpenNotice::Issue(AttachmentSyncIssue::PendingDownload) => (
            NotificationType::Info,
            I18nKey::AttachmentPendingDownloadNotice,
        ),
        AttachmentOpenNotice::PrepareFailed(PrepareAttachmentErrorKind::UnrecoverableMissing) => (
            NotificationType::Error,
            I18nKey::AttachmentUnrecoverableMissingNotice,
        ),
        AttachmentOpenNotice::PrepareFailed(_) => (
            NotificationType::Error,
            I18nKey::AttachmentRestoreFailedNotice,
        ),
        AttachmentOpenNotice::OpenFailed => {
            (NotificationType::Error, I18nKey::AttachmentOpenFailedNotice)
        }
    }
}

impl super::super::MainWindow {
    pub(crate) fn open_pdf_preview_with_attachment(
        &mut self,
        literature: Arc<Literature>,
        attachment_id: String,
        cx: &mut Context<Self>,
    ) {
        let Some(attachment) = literature
            .attachments
            .iter()
            .find(|attachment| attachment.id == attachment_id)
        else {
            return;
        };
        if !is_pdf_attachment(attachment) {
            return;
        }

        let app = self.app.clone();
        let language = app.current_language();
        let title = attachment.file_name.clone();
        let this_weak = cx.entity().downgrade();
        cx.spawn(move |_, cx: &mut gpui::AsyncApp| {
            let mut cx = cx.clone();
            async move {
                match app.prepare_attachment_for_open(&attachment_id).await {
                    Ok(prepared) => {
                        if let Some(issue) = prepared.issue.clone() {
                            cx.update(|cx| {
                                let (notice, key) =
                                    attachment_open_notice_kind(AttachmentOpenNotice::Issue(issue));
                                show_notification(notice, t(key, language).to_string(), cx);
                            });
                        }
                        let path = prepared.local_path;
                        let _ = this_weak.update(&mut cx, |main, cx| {
                            let app = main.app.clone();
                            let literature = literature.clone();
                            let attachment_id = attachment_id.clone();
                            let title = if title.is_empty() {
                                path.file_name().map_or_else(String::new, |name| {
                                    name.to_string_lossy().into_owned()
                                })
                            } else {
                                title
                            };
                            let window_size = size(px(1100.0), px(820.0));
                            let bounds = Bounds::centered(None, window_size, cx);
                            let open_task = cx.open_window(
                                WindowOptions {
                                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                                    titlebar: Some(TitleBar::title_bar_options()),
                                    app_owns_titlebar_drag: true,
                                    is_resizable: true,
                                    is_minimizable: true,
                                    kind: WindowKind::Normal,
                                    window_min_size: Some(size(px(800.0), px(500.0))),
                                    ..Default::default()
                                },
                                move |window, cx| {
                                    window.set_window_title(&title);
                                    let view = cx.new(|cx| {
                                        crate::ui::views::pdf_preview::PdfPreviewWindow::new(
                                            app,
                                            literature,
                                            attachment_id,
                                            path,
                                            cx,
                                        )
                                    });
                                    let root = cx.new(|cx| Root::new(view, window, cx));
                                    window.defer(cx, |window, _| window.activate_window());
                                    root
                                },
                            );
                            cx.spawn(move |_, _cx: &mut gpui::AsyncApp| async move {
                                if let Err(error) = open_task.await {
                                    error!("MainWindow: 无法开启 PDF 预览窗口: {error:?}");
                                }
                            })
                            .detach();
                        });
                    }
                    Err(error) => {
                        error!("MainWindow: PDF 预览准备附件失败: {error}");
                        let kind = classify_prepare_attachment_error(&error);
                        cx.update(|cx| {
                            let (notice, key) = attachment_open_notice_kind(
                                AttachmentOpenNotice::PrepareFailed(kind),
                            );
                            show_notification(notice, t(key, language).to_string(), cx);
                        });
                    }
                }
            }
        })
        .detach();
    }

    pub fn open_pdf_viewer(&mut self, lit: Arc<Literature>, cx: &mut Context<Self>) {
        let preferred_att_id = lit
            .attachments
            .iter()
            .find(|a| a.is_main)
            .or_else(|| {
                lit.attachments
                    .iter()
                    .find(|a| a.file_path.to_lowercase().ends_with(".pdf"))
            })
            .map(|a| a.id.clone());

        if let Some(att_id) = preferred_att_id {
            self.open_pdf_viewer_with_attachment(lit, att_id, cx);
        } else {
            error!("MainWindow: 该文献没有 PDF 附件");
        }
    }

    pub fn open_pdf_viewer_with_attachment(
        &mut self,
        lit: Arc<Literature>,
        attachment_id: String,
        cx: &mut Context<Self>,
    ) {
        let att = match lit.attachments.iter().find(|a| a.id == attachment_id) {
            Some(a) => a.clone(),
            None => {
                error!("MainWindow: 未找到指定附件 ID: {attachment_id}");
                return;
            }
        };

        let lang = self.app.current_language();
        let app = self.app.clone();
        let att_id = att.id.clone();
        let lit_clone = lit.clone();
        let this_weak = cx.entity().downgrade();

        cx.spawn(move |_, cx: &mut gpui::AsyncApp| {
            let cx = cx.clone();
            async move {
                let mut cx = cx;
                match app.prepare_attachment_for_open(&att_id).await {
                    Ok(prepared) => {
                        cx.update(|cx| {
                            if let Some(issue) = prepared.issue.clone() {
                                let (nt, key) =
                                    attachment_open_notice_kind(AttachmentOpenNotice::Issue(issue));
                                show_notification(nt, t(key, lang).to_string(), cx);
                            }
                        });
                        let _ = this_weak.update(&mut cx, |mw, cx| {
                            mw.open_pdf_viewer_with_path(lit_clone, Some(prepared.local_path), cx);
                        });
                    }
                    Err(e) => {
                        error!("MainWindow: 异步准备附件失败: {e}");
                        let kind = classify_prepare_attachment_error(&e);
                        cx.update(|cx| {
                            let (nt, key) = attachment_open_notice_kind(
                                AttachmentOpenNotice::PrepareFailed(kind),
                            );
                            show_notification(nt, t(key, lang).to_string(), cx);
                        });
                    }
                }
            }
        })
        .detach();
    }

    pub(crate) fn close_attachment_reader_for_update(
        &mut self,
        attachment_id: &str,
        cx: &mut Context<Self>,
    ) -> Option<(Arc<Literature>, PathBuf)> {
        let controller = self.pdf_window_controller.as_ref()?.upgrade()?;
        let handle = self.pdf_window_handle?;
        handle
            .update(cx, |_, window, cx| {
                controller.update(cx, |controller, cx| {
                    controller.close_attachment_for_update(attachment_id, window, cx)
                })
            })
            .ok()
            .flatten()
    }

    pub fn open_pdf_viewer_with_path(
        &mut self,
        lit: Arc<Literature>,
        preferred_path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = preferred_path.or_else(|| {
            lit.attachments
                .iter()
                .find(|a| a.is_main)
                .map(|a| PathBuf::from(&a.file_path))
                .or_else(|| {
                    lit.attachments
                        .iter()
                        .find(|a| a.file_path.to_lowercase().ends_with(".pdf"))
                        .map(|a| PathBuf::from(&a.file_path))
                })
        }) else {
            error!("MainWindow: 该文献没有 PDF 附件");
            return;
        };

        info!("MainWindow: 尝试打开 PDF 阅读器, 路径: {:?}", path);
        if !path.exists() {
            error!("MainWindow: PDF 文件不存在: {:?}", path);
            let lang = self.app.current_language();
            show_notification(
                NotificationType::Error,
                format!(
                    "{}: {}",
                    t(I18nKey::FileNotFoundTitle, lang),
                    tf(I18nKey::FileNotFoundMsg, lang, &[&format!("{:?}", path)])
                ),
                cx,
            );
            return;
        }

        let doc_id = lit
            .attachments
            .iter()
            .find(|a| a.file_path == path.to_string_lossy())
            .map(|a| format!("{}::{}", lit.id, a.id))
            .unwrap_or_else(|| lit.id.clone());

        let this_weak = cx.entity().downgrade();

        // 尝试升级已有的 PDF 窗口控制器并置顶
        if let Some(ref weak_ctrl) = self.pdf_window_controller
            && let Some(controller) = weak_ctrl.upgrade()
            && let Some(ref handle) = self.pdf_window_handle
        {
            info!("MainWindow: 独立 PDF 窗口已处于开启状态，添加并激活 PDF 标签: {doc_id}");
            controller.update(cx, |this, cx| {
                this.open_pdf(lit.clone(), path.clone(), cx);
            });
            let _ = handle.update(cx, |_, window, _| {
                window.activate_window();
            });
            return;
        }

        // 否则，开启全新独立的 PDF 窗口
        info!("MainWindow: 开启全新独立的 PDF 窗口以阅读 PDF: {doc_id}");
        let app = self.app.clone();

        let lit_for_cb = lit.clone();
        let path_for_cb = path.clone();
        let controller_weak = Arc::new(std::sync::Mutex::new(None));
        let controller_weak_cb = controller_weak.clone();

        let screen_size = cx
            .displays()
            .first()
            .map(|d| d.bounds().size)
            .unwrap_or_else(|| gpui::size(px(1920.0), px(1080.0)));
        let initial_size = gpui::size(
            px(screen_size.width.as_f32() * 0.9),
            px(screen_size.height.as_f32() * 0.9),
        );
        let window_bounds = Some(gpui::WindowBounds::Maximized(gpui::Bounds::centered(
            None,
            initial_size,
            cx,
        )));

        let self_handle = self.self_handle;
        let open_task = cx.open_window(
            gpui::WindowOptions {
                window_bounds,
                titlebar: Some(TitleBar::title_bar_options()),
                app_owns_titlebar_drag: true,
                is_resizable: true,
                is_minimizable: true,
                kind: gpui::WindowKind::Normal,
                window_min_size: Some(size(px(800.0), px(500.0))),
                ..Default::default()
            },
            move |window, cx| {
                let controller = cx.new(|cx| PdfWindowController::new(app, Some(self_handle), cx));
                *controller_weak_cb.lock().unwrap() = Some(controller.downgrade());

                controller.update(cx, |this, cx| {
                    this.open_pdf(lit_for_cb, path_for_cb, cx);
                });

                let root = cx.new(|cx| Root::new(controller.clone(), window, cx));

                // 监听窗口释放以清理句柄
                let this_weak_for_release = this_weak.clone();
                cx.observe_release(&root, move |_, cx| {
                    if let Some(this) = this_weak_for_release.upgrade() {
                        this.update(cx, |this, cx| {
                            info!("MainWindow: 监测到独立 PDF 窗口已释放，清空关联句柄");
                            this.pdf_window_handle = None;
                            this.pdf_window_controller = None;
                            cx.notify();
                        });
                    }
                })
                .detach();

                // Windows/macOS 下显式前台激活
                window.defer(cx, |window, _| {
                    window.activate_window();
                });

                root
            },
        );

        cx.spawn(
            move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                let mut cx = cx.clone();
                async move {
                    match open_task.await {
                        Ok(handle) => {
                            let weak_controller = controller_weak
                                .lock()
                                .unwrap()
                                .take()
                                .expect("Controller should be initialized");

                            // 将窗口句柄和控制器弱引用保存到 MainWindow 中
                            let _ = this.update(&mut cx, |this, _| {
                                this.pdf_window_handle = Some(handle);
                                this.pdf_window_controller = Some(weak_controller);
                            });
                        }
                        Err(e) => {
                            error!("MainWindow: 无法开启独立 PDF 窗口: {:?}", e);
                        }
                    }
                }
            },
        )
        .detach();
    }
}

fn is_pdf_attachment(attachment: &models::Attachment) -> bool {
    attachment
        .mime_type
        .as_deref()
        .is_some_and(|mime_type| mime_type.eq_ignore_ascii_case("application/pdf"))
        || attachment.file_name.to_ascii_lowercase().ends_with(".pdf")
        || attachment.file_path.to_ascii_lowercase().ends_with(".pdf")
}

#[cfg(test)]
mod tests {
    use super::*;
    use services::notify::AttachmentOpenNotice;
    use services::sync::attachments::{AttachmentSyncIssue, PrepareAttachmentErrorKind};

    #[test]
    fn attachment_open_notice_mapping_covers_all_variants() {
        // `NotificationType` 与 `I18nKey` 均未实现 `PartialEq`，统一用 discriminant 比较。
        let map = |notice: AttachmentOpenNotice| -> (
            std::mem::Discriminant<NotificationType>,
            std::mem::Discriminant<I18nKey>,
        ) {
            let (nt, key) = attachment_open_notice_kind(notice);
            (std::mem::discriminant(&nt), std::mem::discriminant(&key))
        };

        // 三种 issue 均有正确映射，且 FileConflict/UnknownDivergence 为 Warning
        assert_eq!(
            map(AttachmentOpenNotice::Issue(
                AttachmentSyncIssue::FileConflict
            )),
            (
                std::mem::discriminant(&NotificationType::Warning),
                std::mem::discriminant(&I18nKey::AttachmentFileConflictNotice)
            )
        );
        assert_eq!(
            map(AttachmentOpenNotice::Issue(
                AttachmentSyncIssue::UnknownDivergence
            )),
            (
                std::mem::discriminant(&NotificationType::Warning),
                std::mem::discriminant(&I18nKey::AttachmentUnknownDivergenceNotice)
            )
        );
        assert_eq!(
            map(AttachmentOpenNotice::Issue(
                AttachmentSyncIssue::PendingDownload
            )),
            (
                std::mem::discriminant(&NotificationType::Info),
                std::mem::discriminant(&I18nKey::AttachmentPendingDownloadNotice)
            )
        );

        // UnrecoverableMissing 单独映射
        assert_eq!(
            map(AttachmentOpenNotice::PrepareFailed(
                PrepareAttachmentErrorKind::UnrecoverableMissing
            )),
            (
                std::mem::discriminant(&NotificationType::Error),
                std::mem::discriminant(&I18nKey::AttachmentUnrecoverableMissingNotice)
            )
        );

        // 其他准备失败映射通用恢复失败文案
        assert_eq!(
            map(AttachmentOpenNotice::PrepareFailed(
                PrepareAttachmentErrorKind::Conflict
            )),
            (
                std::mem::discriminant(&NotificationType::Error),
                std::mem::discriminant(&I18nKey::AttachmentRestoreFailedNotice)
            )
        );

        // 系统打开失败单独映射
        assert_eq!(
            map(AttachmentOpenNotice::OpenFailed),
            (
                std::mem::discriminant(&NotificationType::Error),
                std::mem::discriminant(&I18nKey::AttachmentOpenFailedNotice)
            )
        );
    }
}
