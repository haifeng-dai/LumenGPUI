//! Loopback HTTP acceptance: random ports/UUIDs, no application config or proxies.
use super::*;
use crate::backend::{DeleteObjectResult, UpdateObjectResult, UploadObjectResult};
use std::collections::HashMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Server {
    endpoint: String,
    task: tokio::task::JoinHandle<()>,
    root: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

impl Server {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let root =
            std::env::temp_dir().join(format!("lumen-http-acceptance-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let task = tokio::spawn(async move {
            let mut objects: HashMap<String, (Vec<u8>, String)> = HashMap::new();
            let mut revision = 0;
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut bytes = Vec::new();
                let split = loop {
                    let mut chunk = [0; 4096];
                    let n = stream.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        break None;
                    }
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(i + 4);
                    }
                    assert!(bytes.len() < 65536);
                };
                let Some(split) = split else {
                    continue;
                };
                let head = String::from_utf8(bytes[..split].to_vec()).unwrap();
                let mut lines = head.lines();
                let mut request = lines.next().unwrap().split_whitespace();
                let method = request.next().unwrap();
                let path = request.next().unwrap().to_owned();
                let headers: HashMap<_, _> = lines
                    .filter_map(|line| line.split_once(':'))
                    .map(|(key, value)| (key.to_ascii_lowercase(), value.trim().to_owned()))
                    .collect();
                let length: usize = headers
                    .get("content-length")
                    .map(|v| v.parse().unwrap())
                    .unwrap_or(0);
                while bytes.len() - split < length {
                    let mut chunk = [0; 4096];
                    let n = stream.read(&mut chunk).await.unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&chunk[..n]);
                }
                let mut status = 200;
                let mut body = Vec::new();
                let mut etag = None;
                if headers.get("authorization").map(String::as_str)
                    != Some("Basic YWNjZXB0YW5jZTp0ZXN0")
                {
                    status = 401;
                } else if method == "PROPFIND" {
                    status = 207;
                    let mut xml = String::from("<d:multistatus xmlns:d=\"DAV:\">");
                    for (key, (_, version)) in &objects {
                        xml.push_str(&format!("<d:response><d:href>{key}</d:href><d:propstat><d:prop><d:resourcetype/><d:getetag>&quot;{version}&quot;</d:getetag></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"));
                    }
                    xml.push_str("</d:multistatus>");
                    body = xml.into_bytes();
                } else if !path.starts_with("/acceptance/objects/v1/") {
                    status = 404;
                } else if method == "PUT" {
                    let existing = objects.get(&path);
                    if headers.get("if-none-match").map(String::as_str) == Some("*")
                        && existing.is_some()
                    {
                        status = 412;
                    } else if let Some(expected) = headers.get("if-match")
                        && existing.is_none_or(|(_, version)| expected != &format!("\"{version}\""))
                    {
                        status = 412;
                    }
                    if status != 412 {
                        revision += 1;
                        let version = format!("rev-{revision}");
                        objects.insert(
                            path,
                            (bytes[split..split + length].to_vec(), version.clone()),
                        );
                        etag = Some(version);
                        status = 201;
                    }
                } else if method == "GET" || method == "HEAD" {
                    match objects.get(&path) {
                        Some((content, version)) => {
                            etag = Some(version.clone());
                            if method == "GET" {
                                body = content.clone();
                            }
                        }
                        None => status = 404,
                    }
                } else if method == "DELETE" {
                    match objects.get(&path) {
                        None => status = 404,
                        Some((_, version))
                            if headers.get("if-match") != Some(&format!("\"{version}\"")) =>
                        {
                            status = 412
                        }
                        Some(_) => {
                            objects.remove(&path);
                            status = 204;
                        }
                    }
                } else {
                    status = 405;
                }
                let etag = etag
                    .map(|v| format!("ETag: \"{v}\"\r\n"))
                    .unwrap_or_default();
                let response = format!(
                    "HTTP/1.1 {status} Acceptance\r\nContent-Length: {}\r\n{etag}Connection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.write_all(&body).await.unwrap();
            }
        });
        Self {
            endpoint,
            task,
            root,
        }
    }

    fn backend(&self, password: &str) -> WebDavBackend {
        WebDavBackend {
            client: Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap(),
            config: RwLock::new(WebDavConfig {
                enabled: true,
                endpoint: self.endpoint.clone(),
                username: "acceptance".into(),
                password: password.into(),
                remote_path: "acceptance".into(),
            }),
        }
    }
}

#[tokio::test]
async fn loopback_two_clients_preserve_bytes_under_create_update_delete_races() {
    let server = Server::start().await;
    let a = server.backend("test");
    let b = server.backend("test");
    let key = format!("objects/v1/{}", uuid::Uuid::new_v4());
    let first = server.root.join("a.pdf");
    let second = server.root.join("b.pdf");
    let original = format!("%PDF-1.7\n{}\n%%EOF", uuid::Uuid::new_v4()).into_bytes();
    std::fs::write(&first, &original).unwrap();
    std::fs::write(&second, b"second independent client").unwrap();
    let version = match a
        .upload_object_if_absent(key.clone(), first.clone())
        .await
        .unwrap()
    {
        UploadObjectResult::Created(v) => v,
        other => panic!("unexpected create: {other:?}"),
    };
    assert_eq!(
        b.upload_object_if_absent(key.clone(), second.clone())
            .await
            .unwrap(),
        UploadObjectResult::AlreadyExists
    );
    assert_eq!(a.list_objects().await.unwrap().len(), 1);
    let downloaded = server.root.join("download.pdf");
    assert_eq!(
        b.download_object(key.clone(), downloaded.clone())
            .await
            .unwrap(),
        Some(version.clone())
    );
    assert_eq!(std::fs::read(&downloaded).unwrap(), original);
    assert_eq!(
        a.update_object_if_version(key.clone(), first.clone(), format!("W/\"{version}\""))
            .await
            .unwrap(),
        UpdateObjectResult::Unsupported
    );
    assert_eq!(
        a.delete_object(key.clone(), "*".into()).await.unwrap(),
        DeleteObjectResult::Unsupported
    );
    let (left, right) = tokio::join!(
        a.update_object_if_version(key.clone(), first.clone(), version.clone()),
        b.update_object_if_version(key.clone(), second.clone(), version.clone()),
    );
    let outcomes = [left.unwrap(), right.unwrap()];
    assert_eq!(
        outcomes
            .iter()
            .filter(|v| matches!(v, UpdateObjectResult::Updated(_)))
            .count(),
        1
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|v| **v == UpdateObjectResult::VersionConflict)
            .count(),
        1
    );
    assert_eq!(
        a.delete_object(key.clone(), version).await.unwrap(),
        DeleteObjectResult::VersionConflict
    );
    let current = a
        .list_objects()
        .await
        .unwrap()
        .pop()
        .unwrap()
        .remote_version;
    assert!(
        server
            .backend("wrong")
            .delete_object(key.clone(), current.clone())
            .await
            .is_err()
    );
    assert_eq!(a.list_objects().await.unwrap().len(), 1);
    assert_eq!(
        a.delete_object(key.clone(), current).await.unwrap(),
        DeleteObjectResult::Deleted
    );
    assert_eq!(
        b.download_object(key.clone(), downloaded).await.unwrap(),
        None
    );
    assert_eq!(
        b.delete_object(key, "old-version".into()).await.unwrap(),
        DeleteObjectResult::AlreadyAbsent
    );
}

#[tokio::test]
async fn loopback_list_failure_keeps_http_context_and_truncated_body_source_chain() {
    for (response, status) in [
        (
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            503,
        ),
        (
            "HTTP/1.1 207 Multi-Status\r\nContent-Length: 4096\r\nContent-Type: application/xml\r\nConnection: close\r\n\r\n<incomplete",
            207,
        ),
    ] {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.windows(4).any(|part| part == b"\r\n\r\n") {
                let mut chunk = [0; 2048];
                let n = stream.read(&mut chunk).await.unwrap();
                assert!(n > 0);
                request.extend_from_slice(&chunk[..n]);
            }
            assert!(request.starts_with(b"PROPFIND "));
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });
        let backend = WebDavBackend {
            client: Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap(),
            config: RwLock::new(WebDavConfig {
                enabled: true,
                endpoint: endpoint.clone(),
                username: "test".into(),
                password: "test-password".into(),
                remote_path: "diagnostics".into(),
            }),
        };
        let error = backend.list_objects().await.unwrap_err();
        server.await.unwrap();
        let full = format!("{error:#}");
        assert!(full.contains(&endpoint));
        assert!(full.contains("PROPFIND"));
        assert!(full.contains(&format!("status={status}")));
        assert!(!full.contains("test-password"));
        if status == 207 {
            assert!(error.chain().count() >= 3, "{full}");
            assert!(
                error.chain().any(|cause| cause.is::<reqwest::Error>()),
                "{full}"
            );
        }
    }
}
