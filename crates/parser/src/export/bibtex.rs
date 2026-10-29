use super::{Exporter, conference_display_name, publication_display_name};
use anyhow::Result;
use models::{Literature, LiteratureType, PublicationType};
use regex::Regex;
use std::fmt::Write;
use std::sync::LazyLock;

/// 匹配连字符串（长度>=1）。仅将长度为 1 的连字符转成 LaTeX 页码区间的 `--`，
/// 已存在的 `--` 等原样保留。用运行长度判断替代环视断言（regex crate 不支持）。
static RE_HYPHEN_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-+").unwrap());

/// BibTeX 格式导出器
pub struct BibTeXExporter;

impl BibTeXExporter {
    fn write_field(s: &mut String, field: &str, value: &str) {
        if !value.trim().is_empty() {
            writeln!(s, "  {field} = {{{value}}},").unwrap();
        }
    }

    fn lit_to_bib(&self, lit: &Literature, abbreviate_journal: bool) -> String {
        let entry_type = match lit.literature_type {
            LiteratureType::Article => "article",
            LiteratureType::Conference => "inproceedings",
            LiteratureType::Book => "book",
            LiteratureType::Thesis => "phdthesis",
            _ => "misc",
        };

        let first_author = lit.authors.first().map_or_else(
            || "Unknown".into(),
            |a| {
                let mut name: String = a
                    .last_name
                    .chars()
                    .filter(|character| character.is_alphabetic())
                    .flat_map(char::to_lowercase)
                    .collect();
                if let Some(first) = name.chars().next() {
                    name.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
                }
                if name.is_empty() {
                    "Unknown".into()
                } else {
                    name
                }
            },
        );
        let year = lit.year.unwrap_or(0);
        let key = format!("{first_author}{year}");

        let mut s = format!("@{entry_type}{{{key},\n");
        Self::write_field(&mut s, "title", &lit.title);

        let authors = lit
            .authors
            .iter()
            .filter(|author| {
                !author.last_name.trim().is_empty()
                    || !author.first_name.trim().is_empty()
                    || author
                        .middle_name
                        .as_deref()
                        .is_some_and(|middle| !middle.trim().is_empty())
            })
            .map(|author| {
                let given = [
                    author.first_name.as_str(),
                    author.middle_name.as_deref().unwrap_or_default(),
                ]
                .into_iter()
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
                match (author.last_name.trim().is_empty(), given.is_empty()) {
                    (true, true) => String::new(),
                    (true, false) => given,
                    (false, true) => author.last_name.clone(),
                    (false, false) => format!("{}, {given}", author.last_name),
                }
            })
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(" and ");
        Self::write_field(&mut s, "author", &authors);

        // 会议论文的 BibTeX 字段由文献类型决定，避免 publication 元数据不一致时导出为 journal。
        if let Some(ref pub_info) = lit.publication {
            let name = publication_display_name(pub_info, abbreviate_journal);
            match lit.literature_type {
                LiteratureType::Conference => {
                    let booktitle = conference_display_name(&name);
                    Self::write_field(&mut s, "booktitle", &booktitle);
                }
                _ => match pub_info.publication_type {
                    PublicationType::Journal => {
                        Self::write_field(&mut s, "journal", &name);
                    }
                    PublicationType::Conference => {
                        Self::write_field(&mut s, "booktitle", &name);
                    }
                    PublicationType::Book => {
                        Self::write_field(&mut s, "booktitle", &name);
                    }
                },
            }
        }
        if let Some(year) = lit.year {
            writeln!(s, "  year = {{{year}}},").unwrap();
        }
        if let Some(ref v) = lit.volume {
            Self::write_field(&mut s, "volume", v);
        }
        if let Some(ref n) = lit.issue {
            Self::write_field(&mut s, "number", n);
        }
        if let Some(ref p) = lit.pages {
            let pages = RE_HYPHEN_RUN.replace_all(p, |caps: &regex::Captures| {
                if caps[0].len() == 1 {
                    "--".to_string()
                } else {
                    caps[0].to_string()
                }
            });
            Self::write_field(&mut s, "pages", &pages);
        }
        if let Some(ref d) = lit.doi {
            Self::write_field(&mut s, "doi", d);
        }
        if entry_type == "misc"
            && let Some(arxiv_id) = lit
                .arxiv_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
        {
            Self::write_field(&mut s, "note", &format!("arXiv: {arxiv_id}"));
        }

        s.push('}');
        s
    }
}

impl Exporter for BibTeXExporter {
    fn format_name(&self) -> &'static str {
        "BibTeX"
    }
    fn export_to_string(&self, items: &[Literature], abbreviate_journal: bool) -> Result<String> {
        let entries: Vec<String> = items
            .iter()
            .map(|lit| self.lit_to_bib(lit, abbreviate_journal))
            .collect();
        Ok(entries.join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalize_pages(pages: &str) -> String {
        RE_HYPHEN_RUN
            .replace_all(pages, |caps: &regex::Captures| {
                if caps[0].len() == 1 {
                    "--".to_string()
                } else {
                    caps[0].to_string()
                }
            })
            .into_owned()
    }

    #[test]
    fn test_single_hyphen_becomes_double() {
        assert_eq!(normalize_pages("3-4"), "3--4");
        assert_eq!(normalize_pages("1024-1030"), "1024--1030");
    }

    #[test]
    fn test_existing_double_hyphen_preserved() {
        assert_eq!(normalize_pages("3--4"), "3--4");
        assert_eq!(normalize_pages("3--4-5"), "3--4--5");
    }
}
