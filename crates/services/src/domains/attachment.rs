use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use log::{debug, error, info, warn};
use models::Attachment;
use models::config::AppConfig;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::context::AppContext;
use crate::library::{AttachmentService, LiteratureService};
use crate::notify::{AttachmentOpenNotice, RefreshMsg};
use crate::runtime::RUNTIME;
use crate::sync::SyncService;
use crate::sync::attachments::{
    PrepareAttachmentErrorKind, PreparedAttachment, classify_prepare_attachment_error,
};
use crate::utils::filename;

/// 附件导入、打开、删除与本地文件巡检领域服务。
///
/// 同步按需下载钩子继续委派给既有 `SyncService::prepare_attachment_for_open`，
/// 不触碰任何同步内部实现。
pub struct AttachmentDomainService {
    ctx: Arc<AppContext>,
    literature_service: Arc<LiteratureService>,
    attachment_service: Arc<AttachmentService>,
    sync_service: Arc<SyncService>,
    notify_data_changed: Arc<dyn Fn() + Send + Sync>,
}

impl AttachmentDomainService {
    #[must_use]
    pub fn new(
        ctx: Arc<AppContext>,
        literature_service: Arc<LiteratureService>,
        attachment_service: Arc<AttachmentService>,
        sync_service: Arc<SyncService>,
        notify_data_changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            ctx,
            literature_service,
            attachment_service,
            sync_service,
            notify_data_changed,
        }
    }

    fn op_notify<R>(&self, op: impl FnOnce() -> Result<R>) -> Result<R> {
        let res = op()?;
        (self.notify_data_changed)();
        Ok(res)
    }

    pub fn import_file_to_literature(
        &self,
        lit_id: &str,
        path: &Path,
        is_main: bool,
    ) -> Result<()> {
        info!(
            "AttachmentDomainService: 导入文件到文献 lit={lit_id}, path='{}', is_main={is_main}",
            path.display()
        );
        let lit = self.ctx.db().get_literature(lit_id)?.ok_or_else(|| {
            warn!("AttachmentDomainService: 导入失败，找不到文献 (id={lit_id})");
            anyhow!("找不到文献")
        })?;
        let (last, first) = lit.authors.first().map_or_else(
            || ("Unknown".to_string(), String::new()),
            |a| (a.last_name.clone(), a.first_name.clone()),
        );
        let opts = filename::filename_options_from_path(
            &last,
            &first,
            lit.year,
            &lit.title,
            &lit.publication
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            path,
            is_main,
        );
        let name = filename::generate_literature_filename(
            &opts,
            Some(&self.ctx.config_snapshot().filename_template),
        );
        let mut new_lit = lit.clone();
        let old_main_paths: Vec<String> = if is_main {
            new_lit
                .attachments
                .iter()
                .filter(|attachment| attachment.is_main)
                .map(|attachment| attachment.file_path.clone())
                .collect()
        } else {
            Vec::new()
        };
        if is_main {
            new_lit.attachments.retain(|a| !a.is_main);
        }
        let result = self.ctx.file_manager().upload_file_with_name(path, &name)?;
        let mut att = models::constructors::create_attachment(
            Uuid::new_v4().to_string(),
            lit_id.to_string(),
            result.final_path.to_string_lossy().to_string(),
            result.final_name,
            result.size,
        );
        att.is_main = is_main;
        new_lit.attachments.push(att);
        new_lit.updated_at = chrono::Local::now().timestamp();
        if let Err(error) = self.op_notify(|| {
            self.literature_service.save_literature(
                self.ctx.db().clone(),
                self.ctx.data_changed_notify(),
                new_lit,
            )
        }) {
            warn!(
                "附件保存失败，原文件已保留；新复制文件留在 {}: {error}",
                result.final_path.display()
            );
            return Err(error);
        }
        for old_path in old_main_paths {
            if let Err(error) = self.ctx.file_manager().trash_file(&old_path) {
                warn!("文件系统: 移入回收站失败 [{old_path}]: {error}");
            }
        }
        Ok(())
    }

    pub fn open_attachment(&self, id: &str) -> Result<()> {
        if self.get_attachment_by_id(id).is_none() {
            warn!("AttachmentDomainService: 打开附件失败，未找到附件记录");
            return Err(anyhow!("未找到附件"));
        }

        let config = self.ctx.config_snapshot();
        let att_id = id.to_string();
        info!("AttachmentDomainService: 触发附件打开准备流程");
        let sync = self.sync_service.clone();
        let refresh_tx = self.ctx.refresh_tx().lock().unwrap().clone();

        RUNTIME.spawn(async move {
            let prepared = sync
                .prepare_attachment_for_open(&att_id)
                .await
                .map_err(|error| classify_prepare_attachment_error(&error));
            if prepared.is_ok()
                && let Some(tx) = &refresh_tx
            {
                let _ = tx.send(RefreshMsg::DataChanged);
            }
            Self::dispatch_open_result(prepared, &refresh_tx, |p| {
                Self::open_file_with_config(p, &config)
            });
        });

        Ok(())
    }

    /// 打开编排的可测试纯函数：类型化 prepare 结果 → 调用最终打开回调 → 广播至多一条通知。
    ///
    /// 唯一通知优先级：`prepare 失败 > open 失败 > issue > 无通知`。
    fn dispatch_open_result(
        prepared: Result<PreparedAttachment, PrepareAttachmentErrorKind>,
        refresh_tx: &Option<broadcast::Sender<RefreshMsg>>,
        open: impl FnOnce(&Path) -> Result<()>,
    ) {
        match prepared {
            Ok(prepared) => {
                if open(prepared.local_path.as_path()).is_err() {
                    error!("AttachmentDomainService: 系统打开附件失败 (category=open_failed)");
                    Self::send_open_notice(refresh_tx, AttachmentOpenNotice::OpenFailed);
                    return;
                }
                if let Some(issue) = prepared.issue {
                    Self::send_open_notice(refresh_tx, AttachmentOpenNotice::Issue(issue));
                }
            }
            Err(kind) => {
                error!("AttachmentDomainService: 准备附件失败 (category={kind:?})");
                Self::send_open_notice(refresh_tx, AttachmentOpenNotice::PrepareFailed(kind));
            }
        }
    }

    fn send_open_notice(
        refresh_tx: &Option<broadcast::Sender<RefreshMsg>>,
        notice: AttachmentOpenNotice,
    ) {
        if let Some(tx) = refresh_tx {
            let _ = tx.send(RefreshMsg::AttachmentOpenNotice(notice));
        }
    }

    pub fn open_literature_main_file(&self, id: &str) -> Result<()> {
        debug!("AttachmentDomainService: 打开文献主文件 (lit_id={id})");
        let att_id = self.ctx.db().get_literature(id)?.and_then(|l| {
            l.attachments
                .iter()
                .find(|a| a.is_main)
                .map(|a| a.id.clone())
        });
        if let Some(aid) = att_id {
            self.open_attachment(&aid)?;
        } else {
            debug!("AttachmentDomainService: 文献无主文件 (lit_id={id})");
        }
        Ok(())
    }

    pub fn delete_attachment_file(&self, id: &str) -> Result<()> {
        let att = self.ctx.db().get_attachment(id)?.ok_or_else(|| {
            warn!("AttachmentDomainService: 删除附件失败，未找到 (id={id})");
            anyhow!("找不到附件")
        })?;
        info!(
            "AttachmentDomainService: 删除附件文件 (id={id}, name='{}')",
            att.file_name
        );
        let path = att.file_path;
        self.op_notify(|| {
            if Path::new(&path).try_exists()? {
                self.ctx.file_manager().trash_file(&path)?;
            }
            self.ctx.db().delete_attachment(id)?;
            Ok(())
        })
    }

    #[must_use]
    pub fn get_attachment_by_id(&self, id: &str) -> Option<Attachment> {
        self.ctx.db().get_attachment(id).unwrap_or(None)
    }

    #[must_use]
    pub fn literature_attachments(&self, literature_id: &str) -> Vec<Attachment> {
        self.attachment_service
            .literature_attachments(self.ctx.db(), literature_id)
    }

    /// 判断文件是否应使用外部程序打开（非 PDF 或启用了外置阅读器时为 true）。
    #[must_use]
    pub fn should_use_external_viewer(&self, path: &str) -> bool {
        let is_pdf = path.to_lowercase().ends_with(".pdf");
        if !is_pdf {
            return true;
        }
        self.ctx.config_snapshot().pdf_viewer.use_custom
    }

    pub fn check_local_files(&self) -> Result<(usize, Vec<String>)> {
        self.attachment_service.check_local_files(self.ctx.db())
    }

    pub fn cleanup_orphaned_files(&self) -> Result<()> {
        info!("AttachmentDomainService: 清理孤立文件...");
        let att_dir = self.ctx.file_manager().get_attachments_dir();
        self.attachment_service
            .cleanup_orphaned_files(self.ctx.db(), &att_dir, |p| {
                self.ctx.file_manager().trash_file(p)
            })
    }

    fn open_file_with_config(path: &Path, config: &AppConfig) -> Result<()> {
        debug!(
            "AttachmentDomainService: 使用系统打开文件 (path='{}')",
            path.display()
        );
        let is_pdf = path.to_string_lossy().to_lowercase().ends_with(".pdf");
        if is_pdf && config.pdf_viewer.use_custom {
            #[cfg(target_os = "macos")]
            if !config.pdf_viewer.macos_app.is_empty() {
                return Ok(Command::new("open")
                    .arg("-a")
                    .arg(&config.pdf_viewer.macos_app)
                    .arg(path)
                    .spawn()
                    .map(|_| ())?);
            }
            #[cfg(target_os = "windows")]
            if !config.pdf_viewer.windows_app.is_empty() {
                return Ok(Command::new(&config.pdf_viewer.windows_app)
                    .arg(path)
                    .spawn()
                    .map(|_| ())?);
            }
        }
        #[cfg(target_os = "macos")]
        Command::new("open").arg(path).spawn()?;
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("cmd")
                .arg("/c")
                .arg("start")
                .arg("")
                .arg(path)
                .creation_flags(0x08000000)
                .spawn()?;
        }
        #[cfg(target_os = "linux")]
        Command::new("xdg-open").arg(path).spawn()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify::RefreshMsg;
    use crate::sync::attachments::{AttachmentSyncIssue, PreparedAttachment};
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::rc::Rc;

    fn trusted_path() -> PathBuf {
        PathBuf::from("/tmp/attachment-open-trusted/paper-v2.pdf")
    }

    fn prepared(
        issue: Option<AttachmentSyncIssue>,
    ) -> Result<PreparedAttachment, PrepareAttachmentErrorKind> {
        Ok(PreparedAttachment {
            attachment_id: "att-1".to_string(),
            local_path: trusted_path(),
            issue,
        })
    }

    struct OpenRun {
        notices: Vec<AttachmentOpenNotice>,
        open_count: usize,
        opened_paths: Vec<PathBuf>,
    }

    fn run_and_collect(
        prepared: Result<PreparedAttachment, PrepareAttachmentErrorKind>,
        open: impl FnOnce(&Path) -> Result<()>,
    ) -> OpenRun {
        let (tx, mut rx) = tokio::sync::broadcast::channel::<RefreshMsg>(16);
        let open_count = Rc::new(Cell::new(0usize));
        let opened_paths = Rc::new(std::cell::RefCell::new(Vec::<PathBuf>::new()));
        let open_count_for_closure = open_count.clone();
        let opened_paths_for_closure = opened_paths.clone();
        let open = move |p: &Path| {
            open_count_for_closure.set(open_count_for_closure.get() + 1);
            opened_paths_for_closure.borrow_mut().push(p.to_path_buf());
            open(p)
        };
        AttachmentDomainService::dispatch_open_result(prepared, &Some(tx), open);
        let mut notices = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let RefreshMsg::AttachmentOpenNotice(n) = msg {
                notices.push(n);
            }
        }
        OpenRun {
            notices,
            open_count: open_count.get(),
            opened_paths: opened_paths.borrow().clone(),
        }
    }

    #[test]
    fn attachment_open_success_without_issue_emits_no_notice() {
        let run = run_and_collect(prepared(None), |_| Ok(()));
        assert!(run.notices.is_empty());
        assert_eq!(run.open_count, 1);
    }

    #[test]
    fn attachment_open_success_with_issue_emits_exactly_one_issue_notice() {
        let cases = [
            AttachmentSyncIssue::FileConflict,
            AttachmentSyncIssue::UnknownDivergence,
            AttachmentSyncIssue::PendingDownload,
        ];
        for issue in cases {
            let run = run_and_collect(prepared(Some(issue.clone())), |_| Ok(()));
            assert_eq!(run.notices.len(), 1, "{issue:?}: 不得双 Toast");
            assert_eq!(run.notices[0], AttachmentOpenNotice::Issue(issue.clone()));
            assert_eq!(run.open_count, 1, "{issue:?}: issue 只读，不阻止打开");
        }
    }

    #[test]
    fn attachment_open_failure_suppresses_issue_and_emits_only_open_failed() {
        let cases = [
            AttachmentSyncIssue::FileConflict,
            AttachmentSyncIssue::UnknownDivergence,
            AttachmentSyncIssue::PendingDownload,
        ];
        for issue in cases {
            let run = run_and_collect(prepared(Some(issue.clone())), |_| {
                Err(anyhow!("cannot spawn"))
            });
            assert_eq!(
                run.notices.len(),
                1,
                "{issue:?}: issue+open 失败只允许一条通知"
            );
            assert_eq!(run.notices[0], AttachmentOpenNotice::OpenFailed);
            assert_eq!(run.open_count, 1);
        }
    }

    #[test]
    fn attachment_open_prepare_failure_propagates_every_kind_without_opening() {
        let kinds = [
            PrepareAttachmentErrorKind::UnrecoverableMissing,
            PrepareAttachmentErrorKind::Conflict,
            PrepareAttachmentErrorKind::BackendUnavailable,
            PrepareAttachmentErrorKind::LocalWrite,
            PrepareAttachmentErrorKind::InvalidState,
        ];
        for kind in kinds {
            let run = run_and_collect(Err(kind), |_| {
                panic!("prepare 失败时不得调用最终打开回调");
            });
            assert_eq!(run.notices.len(), 1, "{kind:?}: 只允许一条通知");
            assert_eq!(run.notices[0], AttachmentOpenNotice::PrepareFailed(kind));
            assert_eq!(run.open_count, 0, "{kind:?}: 不得打开");
        }
    }

    #[test]
    fn attachment_open_callback_receives_exactly_prepared_local_path() {
        let run = run_and_collect(prepared(None), |_| Ok(()));
        assert_eq!(run.open_count, 1);
        assert_eq!(run.opened_paths.len(), 1);
        assert_eq!(run.opened_paths[0], trusted_path());
    }

    #[test]
    fn attachment_open_receiver_closed_on_success_does_not_panic() {
        let (tx, rx) = tokio::sync::broadcast::channel::<RefreshMsg>(16);
        drop(rx);
        let open_count = Rc::new(Cell::new(0usize));
        let open_count_clone = open_count.clone();
        AttachmentDomainService::dispatch_open_result(prepared(None), &Some(tx), move |_| {
            open_count_clone.set(open_count_clone.get() + 1);
            Ok(())
        });
        assert_eq!(open_count.get(), 1, "通知通道失败不改变打开行为");
    }

    #[test]
    fn attachment_open_receiver_closed_on_open_failure_does_not_panic() {
        let (tx, rx) = tokio::sync::broadcast::channel::<RefreshMsg>(16);
        drop(rx);
        let open_count = Rc::new(Cell::new(0usize));
        let open_count_clone = open_count.clone();
        AttachmentDomainService::dispatch_open_result(prepared(None), &Some(tx), move |_| {
            open_count_clone.set(open_count_clone.get() + 1);
            Err(anyhow!("cannot spawn"))
        });
        assert_eq!(open_count.get(), 1, "通知通道失败不改变打开行为");
    }
}
