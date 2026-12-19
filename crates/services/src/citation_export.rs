//! 引用导出领域服务（`CitationExportService`）
//!
//! 统一封装 BibTeX / IEEE / Elsevier 引用导出逻辑，自动从 `AppContext` 读取
//! `config.citation.abbreviate_journal`，避免 UI 视图与菜单直接依赖 `parser::export`。

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::Result;
use parser::export::{ExportFormat, ExportManager};

use crate::context::AppContext;

/// 对外暴露的引用导出格式枚举（屏蔽底层 `parser::export::ExportFormat`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CitationFormat {
    BibTeX,
    IEEE,
    Elsevier,
}

impl From<CitationFormat> for ExportFormat {
    fn from(value: CitationFormat) -> Self {
        match value {
            CitationFormat::BibTeX => ExportFormat::BibTeX,
            CitationFormat::IEEE => ExportFormat::IEEE,
            CitationFormat::Elsevier => ExportFormat::Elsevier,
        }
    }
}

/// 引用导出服务。
pub struct CitationExportService {
    ctx: Arc<AppContext>,
    export_manager: Arc<ExportManager>,
}

impl CitationExportService {
    #[must_use]
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            ctx,
            export_manager: Arc::new(ExportManager::new()),
        }
    }

    /// 按指定格式导出选中 ID 列表对应的文献引用文本；自动应用配置中的期刊缩写开关。
    pub fn export_literatures(&self, ids: &[String], format: CitationFormat) -> Result<String> {
        if ids.is_empty() {
            return Ok(String::new());
        }
        let id_set: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let lits: Vec<_> = self
            .ctx
            .db()
            .get_all_literatures()?
            .into_iter()
            .filter(|l| id_set.contains(l.id.as_str()))
            .collect();
        if lits.is_empty() {
            return Ok(String::new());
        }
        let abbreviate_journal = self.ctx.config_snapshot().citation.abbreviate_journal;
        self.export_manager
            .export_to_string(format.into(), &lits, abbreviate_journal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::Database;
    use database::state::LocalStateManager;
    use file::LocalFileManager;
    use models::PublicationType;
    use models::constructors::{create_author, create_literature, create_publication};
    use models::local_state::AppUiState;
    use std::sync::{Mutex, RwLock};

    #[test]
    fn export_literatures_respects_abbreviate_journal_config() {
        let root =
            std::env::temp_dir().join(format!("lumen-cite-svc-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Arc::new(Database::new(":memory:").unwrap());
        let lsm = Arc::new(LocalStateManager::new(root.clone()));
        lsm.init().unwrap();
        let fm = LocalFileManager::new(root.join("attachments")).unwrap();
        let mut config = crate::config::default_app_config();
        config.base_dir = root.clone();
        config.attachment_path = root.join("attachments");
        config.citation.abbreviate_journal = false;

        let ctx = Arc::new(AppContext::new(
            db.clone(),
            Arc::new(RwLock::new(AppUiState::default())),
            lsm,
            fm,
            config.clone(),
            Arc::new(Mutex::new(None)),
        ));
        let svc = CitationExportService::new(ctx.clone());

        let mut lit = create_literature(uuid::Uuid::new_v4().to_string(), "Deep Learning");
        lit.authors.push(create_author("Doe", "Jane"));
        lit.year = Some(2025);
        let mut publication = create_publication(
            "IEEE Transactions on Pattern Analysis and Machine Intelligence",
            PublicationType::Journal,
        );
        publication.abbreviation = Some("IEEE Trans. Pattern Anal. Mach. Intell.".into());
        lit.publication = Some(publication);
        db.insert_literature(&lit).unwrap();

        let ids = vec![lit.id.clone()];
        let full_out = svc.export_literatures(&ids, CitationFormat::IEEE).unwrap();
        assert!(
            full_out.contains("IEEE Transactions on Pattern Analysis and Machine Intelligence"),
            "expected full journal name, got: {full_out}"
        );

        let mut abbr_cfg = config;
        abbr_cfg.citation.abbreviate_journal = true;
        ctx.set_config(abbr_cfg);

        let abbr_out = svc.export_literatures(&ids, CitationFormat::IEEE).unwrap();
        assert!(
            abbr_out.contains("IEEE Trans. Pattern Anal. Mach. Intell."),
            "expected abbreviated journal name, got: {abbr_out}"
        );

        let bib_out = svc
            .export_literatures(&ids, CitationFormat::BibTeX)
            .unwrap();
        assert!(bib_out.contains("Deep Learning"));
        assert!(
            svc.export_literatures(&[], CitationFormat::BibTeX)
                .unwrap()
                .is_empty()
        );

        drop(svc);
        drop(ctx);
        std::fs::remove_dir_all(&root).ok();
    }
}
