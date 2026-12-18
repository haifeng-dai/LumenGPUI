use anyhow::{Result, anyhow};
use log::{debug, error, info, warn};
use models::Literature;
use parser::{ArxivParser, BibTeXParser, DblpParser, DoiParser, OpenAlexParser};

/// 解析管理模块
///
/// 负责协调各种解析后端，为 UI 提供高级异步接口
pub struct FetcherService;

impl Default for FetcherService {
    fn default() -> Self {
        Self::new()
    }
}

impl FetcherService {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    pub async fn parse_doi(&self, doi: &str) -> Result<Literature> {
        let normalized = DoiParser::normalize_doi(doi);
        info!("解析管理: 正在通过 DOI 解析文献: {normalized}");
        let url = DoiParser::crossref_url(doi);
        debug!("解析器: [Crossref] 请求 URL: {url}");

        let response = reqwest::Client::new()
            .get(&url)
            .header("User-Agent", parser::USER_AGENT)
            .send()
            .await?;

        if !response.status().is_success() {
            error!(
                "解析器: [Crossref] 解析失败，状态码: {}",
                response.status()
            );
            return Err(anyhow!("DOI 解析失败，状态码: {}", response.status()));
        }

        let raw = response.text().await?;
        let lit = DoiParser::parse_crossref_response(doi, &raw)?;
        info!("解析管理: DOI 解析成功: '{}'", lit.title);
        Ok(lit)
    }

    /// 从 arXiv ID 解析文献信息
    pub async fn parse_arxiv(&self, arxiv_id: &str) -> Result<Literature> {
        let id = ArxivParser::normalize_id(arxiv_id);
        info!("解析管理: 正在通过 arXiv ID 解析文献: {id}");
        let url = ArxivParser::query_url(arxiv_id);
        debug!("解析器: [arXiv] 请求 URL: {url}");

        let resp = reqwest::Client::new()
            .get(&url)
            .header(
                "User-Agent",
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
            )
            .send()
            .await?;

        let status = resp.status();
        let text_content = resp.text().await?;

        if !status.is_success() {
            error!("解析器: [arXiv] 请求失败，状态码: {status}, 响应: {text_content}");
            return Err(anyhow!("arXiv 请求失败，状态码: {status}"));
        }

        let lit = ArxivParser::parse_feed_xml(arxiv_id, &text_content)?;
        info!("解析管理: arXiv 解析成功: '{}'", lit.title);
        Ok(lit)
    }

    /// 解析 BibTeX 文本内容
    pub fn parse_bibtex(&self, content: &str) -> Result<Vec<Literature>> {
        info!("解析管理: 正在解析 BibTeX 内容 (长度: {})", content.len());
        let result = BibTeXParser::parse(content);
        match &result {
            Ok(lits) => info!("解析管理: BibTeX 解析成功，获取到 {} 篇文献", lits.len()),
            Err(e) => error!("解析管理: BibTeX 解析失败: {e}"),
        }
        result
    }

    /// 从 DBLP 搜索文献
    pub async fn search_dblp(&self, query: &str) -> Result<Vec<Literature>> {
        info!("解析管理: 正在 DBLP 搜索: '{query}'");
        let url = DblpParser::search_url(query);
        debug!("解析器: [DBLP] 请求 URL: {url}");

        let response = reqwest::Client::new()
            .get(&url)
            .header("User-Agent", parser::USER_AGENT)
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let err_body = response
                .text()
                .await
                .unwrap_or_else(|_| "无法读取响应体".to_string());
            error!(
                "解析器: [DBLP] 搜索失败，状态码: {status}, 错误响应内容 (前1000字): {}",
                err_body.chars().take(1000).collect::<String>()
            );
            return Err(anyhow!("DBLP 搜索失败，状态码: {status}"));
        }

        let raw = response.text().await?;
        let lits = DblpParser::parse_search_response(&raw)?;
        info!("解析管理: DBLP 搜索完成，获取到 {} 个结果", lits.len());
        Ok(lits)
    }

    /// 从 `OpenAlex` 搜索文献
    pub async fn search_openalex(&self, query: &str, limit: usize) -> Result<Vec<Literature>> {
        info!("解析管理: 正在 OpenAlex 搜索: '{query}' (限制: {limit})");
        let url = OpenAlexParser::search_url(query, limit);
        debug!("解析器: [OpenAlex] 请求 URL: {url}");

        let response = reqwest::Client::new()
            .get(&url)
            .header("User-Agent", parser::USER_AGENT)
            .send()
            .await?;

        if !response.status().is_success() {
            error!(
                "解析器: [OpenAlex] 搜索失败，状态码: {}",
                response.status()
            );
            return Err(anyhow!(
                "OpenAlex search failed with status: {}",
                response.status()
            ));
        }

        let raw = response.text().await?;
        let lits = OpenAlexParser::parse_search_response(&raw)?;
        info!("解析管理: OpenAlex 搜索完成，获取到 {} 个结果", lits.len());
        Ok(lits)
    }

    /// 通过 `OpenAlex` 解析 DOI（校验返回的 DOI 与请求一致）
    pub async fn parse_openalex(&self, doi: &str) -> Result<Literature> {
        info!("解析管理: 正在通过 OpenAlex 解析 DOI: {doi}");
        let url = OpenAlexParser::resolve_url(doi);
        let response = reqwest::Client::new()
            .get(&url)
            .header("User-Agent", parser::USER_AGENT)
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            error!("解析管理: OpenAlex 解析失败 ({doi}): 状态码 {status}");
            return Err(anyhow!("OpenAlex DOI request failed with status: {status}"));
        }

        let raw = response.text().await?;
        let work = OpenAlexParser::parse_work_response(&raw)?;
        let expected = OpenAlexParser::normalize_doi(doi);
        let matches = work
            .doi
            .as_deref()
            .map(OpenAlexParser::normalize_doi)
            .is_some_and(|actual| !actual.is_empty() && actual.eq_ignore_ascii_case(expected));
        if !matches {
            return Err(anyhow!(
                "OpenAlex returned a work without the requested DOI"
            ));
        }
        info!("解析管理: OpenAlex 解析成功: '{}'", work.title);
        Ok(work)
    }

    /// 搜索 DBLP 并返回最佳匹配结果
    pub async fn resolve_dblp_best_match(&self, query: &str) -> Result<Literature> {
        info!("解析管理: 正在获取 DBLP 最佳匹配: '{query}'");
        let results = self.search_dblp(query).await?;
        results.into_iter().next().ok_or_else(|| {
            warn!("解析管理: DBLP 搜索 '{query}' 未找到匹配结果");
            anyhow::anyhow!("未找到匹配结果")
        })
    }

    /// 搜索 `OpenAlex` 并返回最佳匹配结果
    pub async fn resolve_openalex_best_match(&self, title: &str) -> Result<Literature> {
        info!("解析管理: 正在获取 OpenAlex 最佳匹配: '{title}'");
        let results = self.search_openalex(title, 5).await?;
        results.into_iter().next().ok_or_else(|| {
            warn!("解析管理: OpenAlex 搜索 '{title}' 未找到匹配结果");
            anyhow::anyhow!("未找到匹配结果")
        })
    }

    /// 通过 `OpenAlex` 自动解析文献：有 DOI 优先精准匹配，否则回退标题搜索
    pub async fn resolve_openalex_auto(&self, lit: &Literature) -> Result<Option<Literature>> {
        if let Some(doi) = lit
            .doi
            .as_deref()
            .filter(|d| !OpenAlexParser::normalize_doi(d).is_empty())
        {
            self.parse_openalex(doi).await.map(Some)
        } else if !lit.title.is_empty() {
            self.resolve_openalex_best_match(&lit.title).await.map(Some)
        } else {
            Ok(None)
        }
    }
}
