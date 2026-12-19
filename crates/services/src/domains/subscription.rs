use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use log::{debug, error, info, warn};
use models::FeedType;
use models::constructors::{create_feed, create_literature, create_publication};
use parser::normalize::sanitize_arxiv_identifiers;
use parser::text;
use uuid::Uuid;

use crate::context::AppContext;
use crate::domains::literature::resolve_smart_targets;
use crate::feed::{FeedService, SubscriptionRefreshResult};
use crate::library::LiteratureService;
use crate::runtime::RUNTIME;

/// 订阅源管理、刷新、订阅条目入库与智能已读/未读领域服务。
pub struct SubscriptionDomainService {
    ctx: Arc<AppContext>,
    feed_service: Arc<FeedService>,
    literature_service: Arc<LiteratureService>,
    notify_data_changed: Arc<dyn Fn() + Send + Sync>,
    request_sync: Arc<dyn Fn() + Send + Sync>,
}

impl SubscriptionDomainService {
    #[must_use]
    pub fn new(
        ctx: Arc<AppContext>,
        feed_service: Arc<FeedService>,
        literature_service: Arc<LiteratureService>,
        notify_data_changed: Arc<dyn Fn() + Send + Sync>,
        request_sync: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            ctx,
            feed_service,
            literature_service,
            notify_data_changed,
            request_sync,
        }
    }

    fn op_notify<R>(&self, op: impl FnOnce() -> Result<R>) -> Result<R> {
        let res = op()?;
        (self.notify_data_changed)();
        Ok(res)
    }

    /// 启动后台订阅定时刷新循环。
    pub fn start_background_loop(&self) {
        self.feed_service
            .clone()
            .start_background_loop(self.ctx.db().clone(), self.notify_data_changed.clone());
    }

    pub fn add_feed(&self, name: String, url: String, interval: u32) -> Result<()> {
        let id = Uuid::new_v4().to_string();
        info!(
            "SubscriptionDomainService: 添加订阅 name='{name}', url='{url}', interval={interval}h, id={id}"
        );
        let mut feed = create_feed(id.clone(), name, FeedType::Rss);
        feed.url = Some(url);
        feed.update_interval = interval;
        self.op_notify(|| self.feed_service.add_feed(self.ctx.db(), feed))?;
        let feed_mgr = self.feed_service.clone();
        let db = self.ctx.db().clone();
        RUNTIME.spawn(async move {
            info!("SubscriptionDomainService: 启动新订阅的首次刷新 (id={id})");
            let _ = feed_mgr.refresh_feed(db, id).await;
        });
        (self.notify_data_changed)();
        Ok(())
    }

    pub fn update_feed(&self, id: String, name: String, url: String, interval: u32) -> Result<()> {
        info!("SubscriptionDomainService: 更新订阅 (id={id})");
        let mut feed = self.ctx.db().get_feed(&id)?.ok_or_else(|| {
            warn!("SubscriptionDomainService: 更新订阅失败，未找到 (id={id})");
            anyhow!("订阅不存在")
        })?;
        feed.name = name;
        feed.url = Some(url);
        feed.update_interval = interval;
        self.op_notify(|| self.feed_service.update_feed(self.ctx.db(), &feed))
    }

    /// 立即刷新单个订阅（手动触发，不等待后台轮询周期）。
    pub fn refresh_feed(&self, id: &str) -> Result<()> {
        info!("SubscriptionDomainService: 手动刷新订阅 (id={id})");
        if self.ctx.db().get_feed(id)?.is_none() {
            warn!("SubscriptionDomainService: 刷新订阅失败，未找到 (id={id})");
            return Err(anyhow!("订阅不存在"));
        }
        let feed_mgr = self.feed_service.clone();
        let db = self.ctx.db().clone();
        let id_owned = id.to_string();
        RUNTIME.spawn(async move {
            if let Err(e) = feed_mgr.refresh_feed(db, id_owned).await {
                error!("SubscriptionDomainService: 手动刷新订阅失败: {e}");
            }
        });
        Ok(())
    }

    /// 刷新所有真实订阅源（不含 `all_subs` / `unread` 虚拟节点）。
    pub fn refresh_all_subscriptions(
        &self,
    ) -> Result<tokio::sync::mpsc::Receiver<SubscriptionRefreshResult>> {
        info!("SubscriptionDomainService: 手动刷新所有订阅");
        let (tx, rx) = tokio::sync::mpsc::channel::<SubscriptionRefreshResult>(64);
        let on_result: Arc<dyn Fn(SubscriptionRefreshResult) + Send + Sync> = Arc::new(move |r| {
            let _ = tx.try_send(r);
        });
        let feed_mgr = self.feed_service.clone();
        let db = self.ctx.db().clone();
        let notify = self.ctx.data_changed_notify();
        RUNTIME.spawn(async move {
            let _ = feed_mgr.refresh_all(db, on_result).await;
            notify();
        });
        Ok(rx)
    }

    pub fn delete_feed(&self, id: &str) -> Result<()> {
        info!("SubscriptionDomainService: 删除订阅 (id={id})");
        self.op_notify(|| self.feed_service.delete_feed(self.ctx.db(), id))
    }

    pub fn set_feed_item_read_status(&self, id: &str, is_read: bool) -> Result<()> {
        self.feed_service
            .update_feed_item_read_status(self.ctx.db(), id, is_read)?;
        (self.request_sync)();
        Ok(())
    }

    pub fn smart_toggle_feed_items_read(
        &self,
        id: &str,
        read: bool,
        selected_ids: &HashSet<String>,
    ) -> Result<()> {
        self.op_notify(|| {
            for aid in resolve_smart_targets(id, selected_ids) {
                self.feed_service
                    .update_feed_item_read_status(self.ctx.db(), &aid, read)?;
            }
            Ok(())
        })
    }

    pub fn delete_selected_feed_items(&self, ids: Vec<String>) -> Result<()> {
        debug!(
            "SubscriptionDomainService: 批量删除订阅项 ({} 条)",
            ids.len()
        );
        for id in ids {
            self.feed_service.delete_feed_item(self.ctx.db(), &id)?;
        }
        (self.notify_data_changed)();
        Ok(())
    }

    /// 原子用例：将单条订阅项导入文献库，并在指定时归入目标文件夹，全流程仅触发一次刷新通知。
    pub fn import_feed_item_to_folder(
        &self,
        item_id: &str,
        folder_id: Option<&str>,
    ) -> Result<String> {
        let mut changed = false;
        let lit_id = self.import_feed_item_inner(item_id, folder_id, &mut changed)?;
        if changed {
            (self.notify_data_changed)();
        }
        Ok(lit_id)
    }

    /// 批量将多条订阅项导入文献库并归入可选文件夹，仅触发一次刷新通知。
    pub fn batch_import_feed_items_to_folder(
        &self,
        item_ids: &[String],
        folder_id: Option<&str>,
    ) -> Result<Vec<String>> {
        let mut imported = Vec::with_capacity(item_ids.len());
        let mut changed = false;
        for item_id in item_ids {
            let lit_id = self.import_feed_item_inner(item_id, folder_id, &mut changed)?;
            imported.push(lit_id);
        }
        if changed {
            (self.notify_data_changed)();
        }
        Ok(imported)
    }

    pub fn add_feed_item_to_library(&self, id: &str) -> Result<String> {
        self.import_feed_item_to_folder(id, None)
    }

    fn import_feed_item_inner(
        &self,
        item_id: &str,
        folder_id: Option<&str>,
        changed: &mut bool,
    ) -> Result<String> {
        let item = self.ctx.db().get_feed_item(item_id)?.ok_or_else(|| {
            warn!("SubscriptionDomainService: 添加订阅项到文献库失败，未找到 (id={item_id})");
            anyhow!("订阅项不存在")
        })?;
        if item.is_added_to_library {
            debug!("SubscriptionDomainService: 订阅项已添加过 (id={item_id}), 尝试查找已有文献");
            if let Some(lit) = self
                .ctx
                .db()
                .get_all_literatures()?
                .iter()
                .find(|l| l.title == item.title)
                .cloned()
            {
                debug!("SubscriptionDomainService: 找到已有文献 id={}", lit.id);
                if let Some(fid) = folder_id {
                    self.literature_service.add_literature_to_folder(
                        self.ctx.db(),
                        &lit.id,
                        fid,
                    )?;
                    *changed = true;
                }
                return Ok(lit.id);
            }
            warn!("SubscriptionDomainService: 订阅项已标记添加但未找到对应文献 (id={item_id})");
            return Err(anyhow!("文献已添加但未找到对应记录"));
        }
        info!(
            "SubscriptionDomainService: 从订阅项创建文献 (id={item_id}, title='{}')",
            item.title.chars().take(40).collect::<String>()
        );
        let lit_id = Uuid::new_v4().to_string();
        let mut lit = create_literature(lit_id.clone(), item.title.clone());
        lit.authors = item.authors.clone();
        lit.year = item.year;
        lit.abstract_text = item.abstract_text.clone();
        lit.doi = item.doi.clone();
        lit.url = item.url.clone();
        sanitize_arxiv_identifiers(&mut lit);
        lit.volume = item.volume.clone();
        lit.issue = item.issue.clone();
        lit.pages = item.pages.clone();
        if let Some(fid) = folder_id {
            lit.folder_ids.push(fid.to_string());
        }
        let pub_type = match item.literature_type {
            models::LiteratureType::Article => models::PublicationType::Journal,
            models::LiteratureType::Conference => models::PublicationType::Conference,
            models::LiteratureType::Book => models::PublicationType::Book,
            models::LiteratureType::Thesis => models::PublicationType::Other,
            models::LiteratureType::Preprint => models::PublicationType::Preprint,
            models::LiteratureType::TechnicalReport => models::PublicationType::TechnicalReport,
            models::LiteratureType::Webpage => models::PublicationType::Webpage,
            models::LiteratureType::Other => models::PublicationType::Other,
        };
        let name = item
            .journal
            .as_deref()
            .map(text::clean_publication_name)
            .unwrap_or_default();
        let mut publication = create_publication(name, pub_type);
        publication.publisher = item.publisher.clone();
        lit.publication = Some(publication);

        self.literature_service.save_literature(
            self.ctx.db().clone(),
            self.ctx.data_changed_notify(),
            lit,
        )?;
        self.feed_service
            .update_feed_item_added_status(self.ctx.db(), item_id, true)?;
        *changed = true;
        Ok(lit_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::constructors::{create_feed_item, create_folder};
    use models::local_state::AppUiState;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, RwLock};

    fn build_subscription_fixture() -> (
        SubscriptionDomainService,
        Arc<AppContext>,
        Arc<AtomicUsize>,
        std::path::PathBuf,
    ) {
        let root = std::env::temp_dir().join(format!("lumen-sub-domain-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("attachments")).unwrap();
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
        let notify_count = Arc::new(AtomicUsize::new(0));
        let notify_clone = notify_count.clone();
        let svc = SubscriptionDomainService::new(
            ctx.clone(),
            Arc::new(FeedService::new()),
            Arc::new(LiteratureService::new()),
            Arc::new(move || {
                notify_clone.fetch_add(1, Ordering::SeqCst);
            }),
            Arc::new(|| {}),
        );
        (svc, ctx, notify_count, root)
    }

    #[test]
    fn import_feed_item_to_folder_is_atomic_and_notifies_once() {
        let (svc, ctx, notify_count, root) = build_subscription_fixture();

        let feed = create_feed("feed-1", "Test RSS", FeedType::Rss);
        ctx.db().insert_feed(&feed).unwrap();
        let folder = create_folder("folder-1", "Reading List", models::FolderType::Custom);
        ctx.db().insert_folder(&folder).unwrap();

        let item = create_feed_item("item-1", "Atomic Import Paper", "feed-1");
        let (revision, _) = ctx.db().read_feed_refresh("feed-1").unwrap();
        ctx.db().apply_feed_refresh(revision, &[item], &[]).unwrap();

        let lit_id = svc
            .import_feed_item_to_folder("item-1", Some("folder-1"))
            .unwrap();
        assert_eq!(notify_count.load(Ordering::SeqCst), 1);

        let lit = ctx.db().get_literature(&lit_id).unwrap().unwrap();
        assert_eq!(lit.title, "Atomic Import Paper");
        assert!(lit.folder_ids.contains(&"folder-1".to_string()));
        assert!(
            ctx.db()
                .get_feed_item("item-1")
                .unwrap()
                .unwrap()
                .is_added_to_library
        );

        // Re-importing the same item into a second folder reuses the existing literature.
        let folder2 = create_folder("folder-2", "Archive", models::FolderType::Custom);
        ctx.db().insert_folder(&folder2).unwrap();
        let lit_id_again = svc
            .import_feed_item_to_folder("item-1", Some("folder-2"))
            .unwrap();
        assert_eq!(lit_id_again, lit_id);
        let lit_after = ctx.db().get_literature(&lit_id).unwrap().unwrap();
        assert!(lit_after.folder_ids.contains(&"folder-1".to_string()));
        assert!(lit_after.folder_ids.contains(&"folder-2".to_string()));
        assert_eq!(notify_count.load(Ordering::SeqCst), 2);

        let _ = std::fs::remove_dir_all(root);
    }
}
