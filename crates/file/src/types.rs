use serde::{Deserialize, Serialize};

/// WebDAV 连接配置（纯数据，serde）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub username: String,
    pub password: String,
    pub remote_path: String,
}

impl WebDavConfig {
    /// Local target scope. URL parsing normalizes scheme/host, never path case.
    pub fn target_fingerprint(&self) -> anyhow::Result<String> {
        use sha2::{Digest, Sha256};
        let mut endpoint = reqwest::Url::parse(&self.endpoint)?;
        if !matches!(endpoint.scheme(), "http" | "https")
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
        {
            anyhow::bail!("Invalid WebDAV endpoint");
        }
        let path = endpoint.path().trim_end_matches('/').to_owned();
        endpoint.set_path(&path);
        let remote = if self.remote_path.is_empty() {
            "Lumen"
        } else {
            self.remote_path.as_str()
        };
        let value = serde_json::to_vec(&(
            "webdav",
            endpoint.as_str().trim_end_matches('/'),
            remote.trim_matches('/'),
            &self.username,
        ))?;
        Ok(Sha256::digest(value)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }
}

impl Default for WebDavConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: String::new(),
            username: String::new(),
            password: String::new(),
            remote_path: "/".to_string(),
        }
    }
}

/// Google Drive 连接配置
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GoogleDriveConfig {
    pub enabled: bool,
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
}
