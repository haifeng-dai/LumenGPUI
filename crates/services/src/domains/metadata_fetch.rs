use std::sync::Arc;

use anyhow::Result;
use log::debug;
use models::{FetchSource, Literature};

use crate::feed::FetcherService;

/// 外部元数据（DOI / arXiv / DBLP / OpenAlex）抓取编排领域服务。
pub struct MetadataFetchDomainService {
    fetcher_service: Arc<FetcherService>,
}

impl MetadataFetchDomainService {
    #[must_use]
    pub fn new(fetcher_service: Arc<FetcherService>) -> Self {
        Self { fetcher_service }
    }

    pub async fn fetch_metadata_from_source(&self, source: FetchSource) -> Result<Literature> {
        debug!("MetadataFetchDomainService: 从外部源获取元数据");
        match source {
            FetchSource::Doi(doi) => self.fetcher_service.parse_doi(&doi).await,
            FetchSource::ArXiv(id) => self.fetcher_service.parse_arxiv(&id).await,
            FetchSource::Dblp(query) => self.fetcher_service.resolve_dblp_best_match(&query).await,
            FetchSource::OpenAlexDoi(doi) => self.fetcher_service.parse_openalex(&doi).await,
            FetchSource::OpenAlexTitle(title) => {
                self.fetcher_service
                    .resolve_openalex_best_match(&title)
                    .await
            }
        }
    }

    #[must_use]
    pub fn fetcher(&self) -> &Arc<FetcherService> {
        &self.fetcher_service
    }
}
