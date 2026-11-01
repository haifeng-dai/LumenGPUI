use crate::{MetadataParser, normalize, text};
use anyhow::{Result, anyhow};
use log::{debug, error, info};
use models::constructors::*;
use models::{Literature, PublicationType};
use quick_xml::de::from_str;
use reqwest::Client;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct Feed {
    #[serde(rename = "entry", default)]
    entry: Option<Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    title: String,
    summary: String,
    published: String,
    #[serde(rename = "author")]
    authors: Vec<ArxivAuthor>,
    #[serde(rename = "id")]
    arxiv_id_url: String,
    #[serde(rename = "journal_ref")]
    journal_ref: Option<String>,
    doi: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ArxivAuthor {
    name: String,
}

pub struct ArxivParser;

impl MetadataParser for ArxivParser {
    fn source_id(&self) -> &'static str {
        "arXiv"
    }

    async fn parse(&self, input: &str) -> Result<Vec<Literature>> {
        let lit = Self::resolve(input).await?;
        Ok(vec![lit])
    }
}

impl ArxivParser {
    pub async fn resolve(arxiv_id: &str) -> Result<Literature> {
        let id = arxiv_id.trim().replace("arXiv:", "").replace("ArXiv:", "");
        info!("解析器: [arXiv] 正在解析 ID: {id}");

        let url = format!("https://export.arxiv.org/api/query?id_list={id}");
        debug!("解析器: [arXiv] 请求 URL: {url}");

        let client = Client::new();
        let resp = client
            .get(&url)
            .header("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .send()
            .await?;

        let status = resp.status();
        let text_content = resp.text().await?;

        if !status.is_success() {
            error!(
                "解析器: [arXiv] 请求失败，状态码: {}, 响应: {}",
                status, text_content
            );
            return Err(anyhow!("arXiv 请求失败，状态码: {status}"));
        }

        debug!(
            "解析器: [arXiv] 响应状态码: {status}, 正文大小: {}, 前200字符: {}",
            text_content.len(),
            &text_content[..text_content.len().min(200)]
        );
        let feed: Feed = from_str(&text_content).map_err(|e| {
            error!(
                "解析器: [arXiv] XML 解析失败: {e}, 响应体 (前500字符): {}",
                &text_content[..text_content.len().min(500)]
            );
            anyhow!("arXiv 响应解析失败: {e}")
        })?;
        debug!("解析器: [arXiv] 成功获取并解析 XML 响应");

        let entry = feed
            .entry
            .ok_or_else(|| anyhow!("未找到对应 arXiv ID 的文献"))?;

        let title = text::clean_title(&entry.title);
        let abstract_text = text::clean_abstract(&entry.summary);
        let raw_id = entry
            .arxiv_id_url
            .split('/')
            .next_back()
            .unwrap_or(&id)
            .to_string();
        // Remove version suffix for cleaner display (e.g., 2301.12345v1 -> 2301.12345)
        let cleaned_arxiv_id = raw_id.split('v').next().unwrap_or(&raw_id).to_string();
        let doi = text::clean_optional_text(entry.doi.as_deref());

        info!("解析器: [arXiv] 成功获取标题: '{title}'");

        let mut lit = create_literature(Uuid::new_v4().to_string(), title);
        lit.arxiv_id = Some(cleaned_arxiv_id);
        lit.doi = doi;
        lit.url = Some(format!("https://arxiv.org/abs/{id}"));

        // 自动规范化标识符 (会清除 arXiv URL 并确保 arxiv_id 格式正确)
        normalize::sanitize_arxiv_identifiers(&mut lit);

        lit.abstract_text = Some(abstract_text);

        // Parse year/month/day from published date (format: "2023-01-25T00:00:00Z")
        if entry.published.len() >= 4 {
            if let Ok(year) = entry.published[0..4].parse::<i32>() {
                lit.year = Some(year);
                debug!("解析器: [arXiv] 解析出版年份: {year}");
            }
            // Update created_at to use the actual publishing date if available
            lit.created_at = crate::time::parse_time_to_ts(&entry.published);
        }
        if entry.published.len() >= 7
            && let Ok(month) = entry.published[5..7].parse::<i32>()
        {
            lit.month = Some(month);
            debug!("解析器: [arXiv] 解析出月份: {month}");
        }
        if entry.published.len() >= 10
            && let Ok(day) = entry.published[8..10].parse::<i32>()
        {
            lit.day = Some(day);
            debug!("解析器: [arXiv] 解析出日: {day}");
        }

        // Try to parse journal_ref for publication info
        if let Some(ref jref) = entry.journal_ref {
            debug!("解析器: [arXiv] 发现期刊引用信息: {jref}");
            let cleaned_journal = text::clean_publication_name(jref);
            if !cleaned_journal.is_empty() {
                lit.publication = Some(create_publication(
                    cleaned_journal,
                    PublicationType::Journal,
                ));
            }
        }
        if lit.publication.is_none() {
            lit.publication = Some(create_publication("", PublicationType::Preprint));
        }

        let mut author_count = 0;
        for a in entry.authors {
            let cleaned_name = text::clean_author_name(&a.name);
            lit.authors
                .push(normalize::create_author_from_display_name(&cleaned_name));
            author_count += 1;
        }
        debug!("解析器: [arXiv] 成功解析出 {author_count} 位作者");

        info!("解析器: [arXiv] 解析完成，标题: '{}'", lit.title);
        Ok(lit)
    }
}
