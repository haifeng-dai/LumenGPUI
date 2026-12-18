//! 导出模块
//!
//! 负责将文献数据导出为多种标准引用格式

mod bibtex;
mod elsevier;
mod ieee;

pub use bibtex::BibTeXExporter;
pub use elsevier::ElsevierExporter;
pub use ieee::IeeeExporter;

use anyhow::Result;
use models::{Literature, Publication, PublicationType};

/// 根据开关返回出版源的展示名：
/// - 期刊（Journal）且开启缩写时，优先使用 `abbreviation`，为空则回退全名；
/// - 会议/图书（或未开启缩写）始终返回全名。
fn publication_display_name(pub_info: &Publication, abbreviate_journal: bool) -> String {
    if abbreviate_journal && pub_info.publication_type == PublicationType::Journal {
        pub_info
            .abbreviation
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&pub_info.name)
            .to_string()
    } else {
        pub_info.name.clone()
    }
}

fn conference_display_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return String::new();
    }
    if name
        .get(.."Proceedings of the".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Proceedings of the"))
    {
        name.to_string()
    } else {
        format!("Proceedings of the {name}")
    }
}

/// 导出器基础 Trait
pub trait Exporter: Send + Sync {
    fn export_to_string(&self, items: &[Literature], abbreviate_journal: bool) -> Result<String>;
}

/// 导出格式枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    IEEE,
    BibTeX,
    Elsevier,
}

/// 导出管理器
pub struct ExportManager;

impl ExportManager {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    pub fn export_to_string(
        &self,
        format: ExportFormat,
        items: &[Literature],
        abbreviate_journal: bool,
    ) -> Result<String> {
        let exporter: Box<dyn Exporter> = match format {
            ExportFormat::IEEE => Box::new(IeeeExporter),
            ExportFormat::BibTeX => Box::new(BibTeXExporter),
            ExportFormat::Elsevier => Box::new(ElsevierExporter),
        };
        exporter.export_to_string(items, abbreviate_journal)
    }
}

impl Default for ExportManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{Publication, create_literature, create_publication};

    fn journal(abbreviation: Option<&str>) -> Publication {
        let mut publication =
            create_publication("Journal of Applied Physics", PublicationType::Journal);
        publication.abbreviation = abbreviation.map(str::to_owned);
        publication
    }

    #[test]
    fn journal_with_abbreviation_uses_it_when_enabled() {
        let publication = journal(Some("J. Appl. Phys."));
        assert_eq!(
            publication_display_name(&publication, true),
            "J. Appl. Phys."
        );
    }

    #[test]
    fn journal_without_abbreviation_falls_back_to_full_name() {
        let missing = journal(None);
        assert_eq!(
            publication_display_name(&missing, true),
            "Journal of Applied Physics"
        );
        let blank = journal(Some("   "));
        assert_eq!(
            publication_display_name(&blank, true),
            "Journal of Applied Physics"
        );
    }

    #[test]
    fn journal_keeps_full_name_when_disabled() {
        let publication = journal(Some("J. Appl. Phys."));
        assert_eq!(
            publication_display_name(&publication, false),
            "Journal of Applied Physics"
        );
    }

    #[test]
    fn non_journal_types_keep_full_name_even_when_enabled() {
        for pub_type in [
            PublicationType::Conference,
            PublicationType::Book,
            PublicationType::BookChapter,
        ] {
            let mut publication = create_publication("Some Venue", pub_type);
            publication.abbreviation = Some("Abbrev.".to_owned());
            assert_eq!(
                publication_display_name(&publication, true),
                "Some Venue",
                "{pub_type:?} must keep the full name"
            );
        }
    }

    #[test]
    fn exporter_honours_abbreviate_flag_end_to_end() {
        let mut literature = create_literature("lit-1", "A Study");
        literature.publication = Some(journal(Some("J. Appl. Phys.")));

        let abbreviated = ExportManager::new()
            .export_to_string(ExportFormat::BibTeX, &[literature.clone()], true)
            .unwrap();
        assert!(abbreviated.contains("J. Appl. Phys."));
        assert!(!abbreviated.contains("Journal of Applied Physics"));

        let full = ExportManager::new()
            .export_to_string(ExportFormat::BibTeX, &[literature], false)
            .unwrap();
        assert!(full.contains("Journal of Applied Physics"));
    }
}
