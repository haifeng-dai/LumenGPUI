use anyhow::{Result, anyhow};
use log::{debug, error};
use reqwest::Client;
use serde::Deserialize;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

pub struct BingFreeBackend {
    client: Client,
}

#[derive(Deserialize)]
struct BingTranslateResponse {
    translations: Vec<BingTranslation>,
}

#[derive(Deserialize)]
struct BingTranslation {
    text: String,
}

impl Default for BingFreeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl BingFreeBackend {
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/113.0.0.0 Safari/537.36 Edg/113.0.1774.42")
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_default(),
        }
    }
}

impl crate::TranslationBackend for BingFreeBackend {
    fn translate(
        &self,
        text: &str,
        target_lang: &str,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
        let client = self.client.clone();
        let text = text.to_string();
        let target_lang = target_lang.to_string();

        Box::pin(async move {
            debug!(
                "BingFreeBackend: 开始翻译, 目标语言={}, 文本长度={}",
                target_lang,
                text.len()
            );
            let url = format!(
                "https://edge.microsoft.com/translate/translatetext?from=auto&to={}&isEnterpriseClient=false",
                urlencoding::encode(&target_lang)
            );
            let resp = client
                .post(&url)
                .header("Content-Type", "application/json")
                .json(&[text])
                .send()
                .await?;

            if !resp.status().is_success() {
                let status = resp.status();
                let body_text = resp.text().await.unwrap_or_default();
                error!("BingFreeBackend: 请求失败: {} - {}", status, body_text);
                return Err(anyhow!("Bing Translate failed: {} - {}", status, body_text));
            }

            let json: Vec<BingTranslateResponse> = resp.json().await?;
            let translated = json
                .first()
                .and_then(|r| r.translations.first())
                .map(|t| t.text.clone())
                .ok_or_else(|| {
                    error!("BingFreeBackend: 响应解析失败");
                    anyhow!("Failed to parse Bing response")
                })?;

            debug!("BingFreeBackend: 翻译成功");
            Ok(translated)
        })
    }
}
