use std::sync::Arc;

use anyhow::{Result, anyhow};
use i18n::{I18nKey, Language, t};
use models::{FetchSource, Literature};
use services::app::MainApp;

use crate::ui::dialogs::FetchMode;
use crate::ui::views::main_window::BatchSource;

/// 为抓取弹窗在 Tokio Runtime 上执行元数据解析/检索。
pub async fn fetch_for_dialog(
    app: Arc<MainApp>,
    mode: FetchMode,
    query: String,
    lang: Language,
) -> Result<Vec<Literature>> {
    let result_handle = super::run_async(async move {
        match mode {
            FetchMode::Doi => app
                .metadata_fetch_domain
                .fetch_metadata_from_source(FetchSource::Doi(query))
                .await
                .map(|lit| vec![lit]),
            FetchMode::ArXiv => app
                .metadata_fetch_domain
                .fetch_metadata_from_source(FetchSource::ArXiv(query))
                .await
                .map(|lit| vec![lit]),
            FetchMode::BibTeX => {
                let results = app.metadata_fetch_domain.fetcher().parse_bibtex(&query)?;
                if results.is_empty() {
                    Err(anyhow!(t(I18nKey::NoContentOrInvalidFormat, lang)))
                } else {
                    Ok(results)
                }
            }
            FetchMode::Dblp => {
                let results = app
                    .metadata_fetch_domain
                    .fetcher()
                    .search_dblp(&query)
                    .await?;
                if results.is_empty() {
                    Err(anyhow!(t(I18nKey::NoMatchFound, lang)))
                } else {
                    Ok(results)
                }
            }
            FetchMode::OpenAlex => {
                let results = app
                    .metadata_fetch_domain
                    .fetcher()
                    .search_openalex(&query, 10)
                    .await?;
                if results.is_empty() {
                    Err(anyhow!(t(I18nKey::NoMatchFound, lang)))
                } else {
                    Ok(results)
                }
            }
        }
    })
    .await;

    match result_handle {
        Ok(res) => res,
        Err(e) => Err(anyhow!("{}: {e}", t(I18nKey::FetchFailed, lang))),
    }
}

/// 在 Tokio Runtime 上按显式来源抓取单篇文献元数据。
pub async fn fetch_single_source(
    app: Arc<MainApp>,
    source: FetchSource,
) -> Result<Result<Literature>, tokio::task::JoinError> {
    super::run_async(async move {
        app.metadata_fetch_domain
            .fetch_metadata_from_source(source)
            .await
    })
    .await
}

/// 在 Tokio Runtime 上通过 OpenAlex 自动匹配单篇文献元数据。
pub async fn fetch_openalex_auto(
    app: Arc<MainApp>,
    lit: Arc<Literature>,
) -> Result<Result<Option<Literature>>, tokio::task::JoinError> {
    super::run_async(async move {
        app.metadata_fetch_domain
            .fetcher()
            .resolve_openalex_auto(&lit)
            .await
    })
    .await
}

/// 在 Tokio Runtime 上执行批量元数据更新中的单条抓取。
pub async fn fetch_batch_metadata_item(
    app: Arc<MainApp>,
    lit: Literature,
    source_type: BatchSource,
) -> Result<Result<Option<Literature>>, tokio::task::JoinError> {
    super::run_async(async move {
        if source_type == BatchSource::OpenAlex {
            app.metadata_fetch_domain
                .fetcher()
                .resolve_openalex_auto(&lit)
                .await
        } else {
            let source = match source_type {
                BatchSource::ArXiv => {
                    crate::ui::views::main_window::utils::extract_arxiv_id(&lit)
                        .map(FetchSource::ArXiv)
                }
                BatchSource::Doi => lit
                    .doi
                    .as_ref()
                    .filter(|d| !d.trim().is_empty())
                    .map(|d| FetchSource::Doi(d.clone())),
                BatchSource::Dblp => {
                    if lit.title.is_empty() {
                        None
                    } else {
                        Some(FetchSource::Dblp(lit.title.clone()))
                    }
                }
                BatchSource::OpenAlex => None,
            };

            match source {
                Some(source) => app
                    .metadata_fetch_domain
                    .fetch_metadata_from_source(source)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    })
    .await
}
