use super::{Exporter, conference_display_name, publication_display_name};
use crate::normalize::author_initials;
use anyhow::Result;
use models::Literature;
use std::fmt::Write;

/// Elsevier (Numbering) 格式导出器
/// 格式示例: [1] J. Doe, J. Smith, Title of Paper, Journal Name 1 (2) (2024) 3-4.
pub struct ElsevierExporter;

impl ElsevierExporter {
    fn format_elsevier(&self, index: usize, lit: &Literature, abbreviate_journal: bool) -> String {
        let mut s = String::new();
        write!(s, "[{}] ", index + 1).unwrap();

        // Authors: J. Doe, J. Smith,
        let authors = lit
            .authors
            .iter()
            .map(|a| {
                let initials = author_initials(a);
                if initials.is_empty() {
                    a.last_name.clone()
                } else if a.last_name.is_empty() {
                    initials
                } else {
                    format!("{} {}", initials, a.last_name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ");

        if !authors.is_empty() {
            s.push_str(&authors);
            s.push_str(", ");
        }

        // Title
        s.push_str(&lit.title);
        s.push_str(", ");

        // Journal and Date info: Journal Name Vol (Issue) (Year) Pages
        let venue = lit.publication.as_ref().map_or_else(String::new, |p| {
            let name = publication_display_name(p, abbreviate_journal);
            if p.publication_type == models::PublicationType::Conference {
                conference_display_name(&name)
            } else {
                name
            }
        });
        if !venue.is_empty() {
            s.push_str(&venue);
            s.push(' ');
        }

        if let Some(ref v) = lit.volume {
            s.push_str(v);
            s.push(' ');
        }

        if let Some(ref n) = lit.issue {
            write!(s, "({n}) ").unwrap();
        }

        if let Some(year) = lit.year {
            write!(s, "({year}) ").unwrap();
        }

        if let Some(ref p) = lit.pages {
            s.push_str(p);
        }

        // 移除末尾多余的空格
        while s.ends_with(' ') {
            s.pop();
        }

        s.push('.');
        s
    }
}

impl Exporter for ElsevierExporter {
    fn format_name(&self) -> &'static str {
        "Elsevier"
    }
    fn export_to_string(&self, items: &[Literature], abbreviate_journal: bool) -> Result<String> {
        let lines: Vec<String> = items
            .iter()
            .enumerate()
            .map(|(i, lit)| self.format_elsevier(i, lit, abbreviate_journal))
            .collect();
        Ok(lines.join("\n"))
    }
}
