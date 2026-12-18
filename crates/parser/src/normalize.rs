use log::debug;
use models::{Author, Literature};
use regex::Regex;

pub fn sanitize_arxiv_identifiers(lit: &mut Literature) {
    let title_preview: String = lit.title.chars().take(60).collect();
    debug!("ID 规范化: 处理文献 '{}' (ID: {})", title_preview, lit.id);
    let has_bibtex_source = lit
        .bibtex_data
        .as_ref()
        .and_then(|data| data.source.as_ref())
        .is_some();
    if !has_bibtex_source {
        if lit.doi.is_none() {
            if let Some(url) = &lit.url
                && (url.contains("doi.org/") || url.contains("dx.doi.org/"))
            {
                let re = Regex::new(r"(?:dx\.)?doi\.org/(.+)").unwrap();
                if let Some(caps) = re.captures(url) {
                    let doi = caps.get(1).unwrap().as_str().trim();
                    let doi = doi.split('?').next().unwrap_or(doi);
                    if !doi.is_empty() {
                        lit.doi = Some(doi.to_string());
                        lit.url = None;
                    }
                }
            }
        } else if let Some(url) = &lit.url
            && (url.contains("doi.org/") || url.contains("dx.doi.org/"))
        {
            lit.url = None;
        }

        if let Some(doi) = &lit.doi
            && doi.starts_with("10.48550/arXiv.")
        {
            let id = doi.replace("10.48550/arXiv.", "").trim().to_string();
            if lit.arxiv_id.is_none() {
                lit.arxiv_id = Some(id);
            }
            lit.doi = None;
        }

        if let Some(url) = &lit.url
            && url.contains("arxiv.org")
        {
            if lit.arxiv_id.is_none() {
                let re = Regex::new(r"(\d{4}\.\d{4,5})").unwrap();
                if let Some(caps) = re.captures(url) {
                    lit.arxiv_id = Some(caps.get(1).unwrap().as_str().to_string());
                } else {
                    let old_re = Regex::new(r"([a-z\-]+/\d{7})").unwrap();
                    if let Some(caps) = old_re.captures(url) {
                        lit.arxiv_id = Some(caps.get(1).unwrap().as_str().to_string());
                    }
                }
            }
            lit.url = None;
        }

        if let Some(doi) = &lit.doi {
            let mut cleaned = doi.trim();
            if cleaned.to_lowercase().starts_with("doi:") {
                cleaned = &cleaned[4..];
            }
            // 移除 URL 前缀，确保存储纯粹的 DOI
            if let Some(stripped) = cleaned
                .strip_prefix("https://doi.org/")
                .or_else(|| cleaned.strip_prefix("http://dx.doi.org/"))
                .or_else(|| cleaned.strip_prefix("http://doi.org/"))
            {
                cleaned = stripped;
            }
            let cleaned = cleaned.trim().to_string();
            lit.doi = if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            };
        }
    }

    if let Some(id) = &lit.arxiv_id {
        let mut cleaned = id.trim();
        if cleaned.to_lowercase().starts_with("arxiv:") {
            cleaned = &cleaned[6..];
        }
        let cleaned = cleaned.trim().to_string();
        lit.arxiv_id = if cleaned.is_empty() {
            None
        } else {
            Some(cleaned)
        };
    }

    // 去除标题末尾多余的句点
    let trimmed_title = lit.title.trim_end_matches('.').trim().to_string();
    if trimmed_title != lit.title {
        debug!("标题规范化: 去除末尾句点 '{}'", lit.title);
        lit.title = trimmed_title;
    }
}

pub fn author_full_name(author: &Author) -> String {
    [
        author.first_name.as_str(),
        author.middle_name.as_deref().unwrap_or_default(),
        author.last_name.as_str(),
    ]
    .into_iter()
    .flat_map(str::split_whitespace)
    .collect::<Vec<_>>()
    .join(" ")
}

fn clean_name_part(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Crossref/BibLaTeX provide the family name separately. Split trailing
/// initials into `middle_name`; leave ambiguous multiword given names intact.
pub fn split_given_name(given: &str) -> (String, Option<String>) {
    let given = clean_name_part(given);
    let parts = given.split_whitespace().collect::<Vec<_>>();
    if parts.len() > 1 && parts[1..].iter().all(|part| is_initial(part)) {
        return (parts[0].to_string(), Some(parts[1..].join(" ")));
    }
    (given, None)
}

fn is_initial(part: &str) -> bool {
    let letters = part.chars().filter(|character| character.is_alphabetic());
    let mut letters = letters;
    letters.next().is_some_and(|_| letters.next().is_none())
        && part
            .chars()
            .all(|character| character.is_alphabetic() || character == '.')
}

pub fn create_author_from_given(family: &str, given: &str) -> Author {
    let (first, middle) = split_given_name(given);
    let mut author = models::constructors::create_author(clean_name_part(family), first);
    author.middle_name = middle;
    author
}

/// Fallback for providers that expose a single display-name string. Keep the
/// existing last-token-as-family convention and only treat trailing initials
/// as a middle name; ambiguous name words remain together in `first_name`.
pub fn create_author_from_display_name(name: &str) -> Author {
    let name = clean_name_part(name);
    if let Some((family, given)) = name.split_once(',')
        && !family.trim().is_empty()
        && !given.trim().is_empty()
    {
        return create_author_from_given(family, given);
    }
    let mut parts = name.split_whitespace().collect::<Vec<_>>();
    if parts.len() < 2 {
        return create_author_from_given(&name, "");
    }
    let family = parts.pop().unwrap_or_default();
    create_author_from_given(family, &parts.join(" "))
}

pub fn author_identity_key(author: &Author) -> String {
    author_identity_key_parts(
        &author.first_name,
        author.middle_name.as_deref(),
        &author.last_name,
    )
}

pub fn author_identity_key_parts(first: &str, middle: Option<&str>, last: &str) -> String {
    [first, middle.unwrap_or_default(), last]
        .into_iter()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Initials for citation styles, preserving initials that are already dotted.
pub fn author_initials(author: &Author) -> String {
    author
        .first_name
        .split_whitespace()
        .take(1)
        .chain(
            author
                .middle_name
                .as_deref()
                .unwrap_or_default()
                .split_whitespace(),
        )
        .map(|part| {
            if part.ends_with('.') {
                part.to_string()
            } else {
                part.chars()
                    .next()
                    .map(|initial| format!("{initial}."))
                    .unwrap_or_default()
            }
        })
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_author_list(s: &str) -> Vec<Author> {
    debug!("作者解析: 输入=\"{}\"", s);
    let result: Vec<Author> = s
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|name| {
            let now = chrono::Local::now().timestamp();
            let mut author = create_author_from_display_name(name);
            author.created_at = now;
            author.updated_at = now;
            author
        })
        .collect();
    debug!("作者解析: 解析出 {} 位作者", result.len());
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{BibtexData, BibtexSource, constructors::create_literature};

    #[test]
    fn arxiv_sanitizing_preserves_bibtex_doi_and_url_fields() {
        let mut item = create_literature("work", "Title");
        item.doi = Some("10.48550/arXiv.2401.01234".into());
        item.url = Some("https://arxiv.org/abs/2401.01234".into());
        item.arxiv_id = Some("2401.01234".into());
        let mut data = BibtexData::from_legacy_type("article");
        data.source = Some(BibtexSource::default());
        item.bibtex_data = Some(data);

        sanitize_arxiv_identifiers(&mut item);

        assert_eq!(item.doi.as_deref(), Some("10.48550/arXiv.2401.01234"));
        assert_eq!(
            item.url.as_deref(),
            Some("https://arxiv.org/abs/2401.01234")
        );
        assert_eq!(item.arxiv_id.as_deref(), Some("2401.01234"));
    }
}

/// Helper to extract arXiv ID from a literature item.
pub fn extract_arxiv_id(lit: &models::Literature) -> Option<String> {
    if let Some(id) = lit.arxiv_id.as_ref().filter(|id| !id.trim().is_empty()) {
        return Some(id.trim().to_string());
    }
    // Also check if DOI has arXiv prefix: 10.48550/arXiv.XXXX.XXXXX
    if let Some(doi) = lit.doi.as_ref() {
        if doi.starts_with("10.48550/arXiv.") {
            return Some(doi.replace("10.48550/arXiv.", "").trim().to_string());
        }
    }
    // Check if URL contains arxiv.org
    if let Some(url) = lit.url.as_ref() {
        if let Some(pos) = url.find("arxiv.org/abs/") {
            let part = &url[pos + "arxiv.org/abs/".len()..];
            let id = part.split(['/', '?', '#']).next().unwrap_or(part).trim();
            if !id.is_empty() {
                return Some(id.to_string());
            }
        } else if let Some(pos) = url.find("arxiv.org/pdf/") {
            let part = &url[pos + "arxiv.org/pdf/".len()..];
            let id = part
                .trim_end_matches(".pdf")
                .split(['/', '?', '#'])
                .next()
                .unwrap_or(part)
                .trim();
            if !id.is_empty() {
                return Some(id.to_string());
            }
        }
    }
    None
}
