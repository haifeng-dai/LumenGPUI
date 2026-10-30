//! Detailed logs stay separate from the stable, localized UI error protocol.
use regex::{Captures, Regex};
use std::{fmt::Display, sync::LazyLock};

pub(crate) fn format_sync_event(
    run_id: &str,
    stage: &str,
    event: &str,
    elapsed_ms: u128,
    fields: &str,
) -> String {
    let mut line =
        format!("[Sync][run={run_id}][stage={stage}] event={event} elapsed_ms={elapsed_ms}");
    if !fields.is_empty() {
        line.push(' ');
        line.push_str(fields);
    }
    line
}

static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:https?|mysql|mariadb|webdavs?)://[^\s<>\"']+"#)
        .expect("valid URL log pattern")
});
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)(\b(?:authorization|proxy[-_]authorization|cookie|set-cookie)\s*[:=]\s*)[^\r\n]*",
    )
    .expect("valid header log pattern")
});
static AUTH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]+").expect("valid auth log pattern")
});
static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?ix)(\b(?:password|passwd|pwd|token|access[_-]token|refresh[_-]token|client[_-]secret|secret|api[_-]?key|authorization|proxy[-_]authorization|cookie|set-cookie|credential|signature)["']?\s*[:=]\s*)(?:\[REDACTED\]|Some\(\s*"(?:\\.|[^"\\])*"\s*\)|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[^\s,;}\])&]+)"#).expect("valid secret log pattern")
});

fn redact(message: &str) -> String {
    let urls = URL.replace_all(message, |capture: &Captures<'_>| {
        let url = &capture[0];
        let (scheme, rest) = url.split_once("://").expect("matched URL scheme");
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, suffix) = rest.split_at(authority_end);
        let authority = authority
            .rsplit_once('@')
            .map(|(_, host)| format!("[REDACTED]@{host}"))
            .unwrap_or_else(|| authority.to_owned());
        // Signed URLs can hide credentials under arbitrary parameter names.
        let path_end = suffix.find(['?', '#']).unwrap_or(suffix.len());
        let hidden = if path_end < suffix.len() {
            "?[REDACTED]"
        } else {
            ""
        };
        format!("{scheme}://{authority}{}{hidden}", &suffix[..path_end])
    });
    let headers = HEADER.replace_all(&urls, "${1}[REDACTED]");
    let auth = AUTH.replace_all(&headers, "${1} [REDACTED]");
    SECRET.replace_all(&auth, "${1}[REDACTED]").into_owned()
}

/// JSON escaping keeps arbitrary server errors on one log line, without truncating the chain.
pub(crate) fn error_details(error: &anyhow::Error) -> String {
    let chain = error
        .chain()
        .map(|cause| redact(&cause.to_string()))
        .collect::<Vec<_>>();
    format!(
        "error_category={} error_chain={}",
        super::error::error_category(error),
        serde_json::to_string(&chain).expect("string vector serializes")
    )
}

/// For typed IO/SQLite errors and existing diagnostic messages; alternate Display preserves anyhow causes.
pub(crate) fn error_message(error: impl Display) -> String {
    serde_json::to_string(&redact(&format!("{error:#}"))).expect("string serializes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_unknown_failure_retains_context_http_status_and_io_cause() {
        let error = anyhow::Error::new(std::io::Error::new(std::io::ErrorKind::ConnectionReset, "peer reset socket"))
            .context("PROPFIND HTTP 502 at https://name:password@dav.test/objects/v1?signature=signed-secret")
            .context("operation=list_objects attachment_round");
        let text = error_details(&error);
        assert!(text.contains("operation=list_objects"));
        assert!(text.contains("PROPFIND HTTP 502"));
        assert!(text.contains("peer reset socket"));
        assert!(text.contains("dav.test/objects/v1"));
        for secret in ["name:", "password@", "signed-secret"] {
            assert!(!text.contains(secret), "{text}");
        }
        let chain: Vec<String> =
            serde_json::from_str(text.split_once("error_chain=").unwrap().1).unwrap();
        assert_eq!(chain.len(), 3);
    }

    #[test]
    fn secrets_are_redacted_in_urls_headers_assignments_and_debug_values() {
        for input in [
            "password=secret-value stage=connect",
            "{\"password\": \"secret-value\", \"status\": 503}",
            "client_secret = 'secret-value'",
            "refresh_token: Some(\"secret-value\")",
            "api-key=secret-value",
            "Authorization: Bearer secret-value",
            "Proxy-Authorization=Basic secret-value",
            "Cookie: session=secret-value; other=value",
            "https://user:secret-value@server/path?arbitrary=secret-value",
            "mysql://user:secret-value@server:3306/library",
            "{\"authorization\": \"Bearer secret-value\"}",
            "{\"Cookie\": \"session=secret-value\"}",
            "{\"proxy_authorization\": \"Basic secret-value\"}",
            "access_token=秘密令牌",
        ] {
            let output = error_message(input);
            assert!(!output.contains("secret-value"), "{output}");
            assert!(!output.contains("秘密令牌"), "{output}");
            assert!(output.contains("REDACTED"), "{output}");
            assert_eq!(redact(&redact(input)), redact(input));
        }
    }

    #[test]
    fn multiline_errors_are_escaped_without_losing_long_diagnostic_text() {
        let message = format!(
            "HTTP 503\ncaused by: {}\n[Sync] fake event",
            "diagnostic ".repeat(1024)
        );
        let error = anyhow::anyhow!(message.clone()).context("remote listing failed");
        let text = error_details(&error);
        assert!(!text.contains('\n'));
        let chain: Vec<String> =
            serde_json::from_str(text.split_once("error_chain=").unwrap().1).unwrap();
        assert_eq!(chain, vec!["remote listing failed".to_owned(), message]);
    }
}
