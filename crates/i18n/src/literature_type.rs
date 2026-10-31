use crate::{I18nKey, Language, t};
use models::{Literature, LiteratureType, PublicationType};

/// The publication container required by a work type, when unambiguous.
pub fn publication_type_for_entry(kind: &str) -> Option<PublicationType> {
    match kind.to_ascii_lowercase().as_str() {
        "article" | "legacy:article" => Some(PublicationType::Journal),
        "inproceedings" | "conference" | "legacy:conference" => Some(PublicationType::Conference),
        "incollection" => Some(PublicationType::Book),
        _ => None,
    }
}

pub fn publication_name_key(kind: Option<&PublicationType>) -> I18nKey {
    match kind {
        Some(PublicationType::Journal) => I18nKey::PublicationJournalName,
        Some(PublicationType::Conference) => I18nKey::PublicationConferenceName,
        Some(PublicationType::Book) => I18nKey::PublicationBookName,
        None => I18nKey::PublicationGenericName,
    }
}

pub fn publication_abbreviation_key(kind: Option<&PublicationType>) -> I18nKey {
    match kind {
        Some(PublicationType::Journal) => I18nKey::PublicationAbbreviation,
        Some(PublicationType::Conference) => I18nKey::PublicationConferenceAbbreviation,
        _ => I18nKey::PublicationGenericAbbreviation,
    }
}

pub fn publication_display_type(literature: &Literature) -> Option<PublicationType> {
    literature
        .publication
        .as_ref()
        .map(|p| p.publication_type.clone())
}

pub fn bibtex_entry_type_label(kind: &str, language: Language) -> String {
    let key = match kind.to_ascii_lowercase().as_str() {
        "article" | "legacy:article" => I18nKey::TypeArticle,
        "book" | "legacy:book" => I18nKey::TypeBook,
        "booklet" => I18nKey::TypeBooklet,
        "inbook" => I18nKey::TypeInBook,
        "incollection" => I18nKey::TypeInCollection,
        "inproceedings" | "conference" | "legacy:conference" => I18nKey::TypeConference,
        "manual" => I18nKey::TypeManual,
        "mastersthesis" => I18nKey::TypeMastersThesis,
        "phdthesis" => I18nKey::TypePhdThesis,
        "proceedings" => I18nKey::TypeProceedings,
        "techreport" | "legacy:technical_report" => I18nKey::TypeTechnicalReport,
        "unpublished" => I18nKey::TypeUnpublished,
        "legacy:thesis" => I18nKey::TypeThesis,
        "legacy:preprint" => I18nKey::TypePreprint,
        "legacy:webpage" => I18nKey::TypeWebpage,
        "misc" | "legacy:other" => I18nKey::TypeOther,
        _ => return kind.to_owned(),
    };
    t(key, language).to_owned()
}

pub fn literature_type_label(literature: &Literature, language: Language) -> String {
    if let Some(publication) = &literature.publication {
        let key = match publication.publication_type {
            PublicationType::Journal => I18nKey::TypeArticle,
            PublicationType::Conference => I18nKey::TypeConference,
            PublicationType::Book => I18nKey::TypeBook,
        };
        return t(key, language).to_owned();
    }
    let Some(data) = literature.bibtex_data.as_ref() else {
        return t(literature.literature_type.i18n_key(), language).to_owned();
    };
    if matches!(data.legacy_type.as_deref(), Some("preprint" | "webpage")) {
        return t(literature.literature_type.i18n_key(), language).to_owned();
    }
    match data.entry_type.as_deref() {
        Some(kind) => bibtex_entry_type_label(kind, language),
        None => t(literature.literature_type.i18n_key(), language).to_owned(),
    }
}

pub trait LiteratureTypeExt {
    fn i18n_key(&self) -> I18nKey;
    fn all() -> Vec<LiteratureType>;
}

impl LiteratureTypeExt for LiteratureType {
    fn i18n_key(&self) -> I18nKey {
        match self {
            LiteratureType::Article => I18nKey::TypeArticle,
            LiteratureType::Book => I18nKey::TypeBook,
            LiteratureType::Conference => I18nKey::TypeConference,
            LiteratureType::Thesis => I18nKey::TypeThesis,
            LiteratureType::Preprint => I18nKey::TypePreprint,
            LiteratureType::TechnicalReport => I18nKey::TypeTechnicalReport,
            LiteratureType::Webpage => I18nKey::TypeWebpage,
            LiteratureType::Other => I18nKey::TypeOther,
        }
    }

    fn all() -> Vec<Self> {
        vec![
            Self::Article,
            Self::Book,
            Self::Conference,
            Self::Thesis,
            Self::Preprint,
            Self::TechnicalReport,
            Self::Webpage,
            Self::Other,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_types_have_distinct_labels_and_only_containers_have_publication_types() {
        let cases = [
            ("article", "期刊论文", Some(PublicationType::Journal)),
            ("book", "书籍", None),
            ("booklet", "小册子", None),
            ("inbook", "书籍部分", None),
            ("incollection", "书籍章节", Some(PublicationType::Book)),
            (
                "inproceedings",
                "会议论文",
                Some(PublicationType::Conference),
            ),
            ("conference", "会议论文", Some(PublicationType::Conference)),
            ("manual", "手册", None),
            ("mastersthesis", "硕士论文", None),
            ("phdthesis", "博士论文", None),
            ("misc", "其他", None),
            ("proceedings", "会议论文集", None),
            ("techreport", "技术报告", None),
            ("unpublished", "未出版作品", None),
            ("legacy:thesis", "学位论文", None),
            ("legacy:preprint", "预印本", None),
            ("legacy:webpage", "网页", None),
            ("customType", "customType", None),
        ];
        for (kind, label, publication) in cases {
            assert_eq!(
                bibtex_entry_type_label(kind, Language::ZhCn),
                label,
                "{kind}"
            );
            assert_eq!(publication_type_for_entry(kind), publication, "{kind}");
        }
    }

    #[test]
    fn inconsistent_publication_uses_generic_labels_without_changing_data() {
        let mut literature =
            models::constructors::create_literature("id", "Title", LiteratureType::Conference);
        literature.bibtex_data = Some(models::BibtexData::from_legacy_type("conference"));
        literature.publication = Some(models::constructors::create_publication(
            "Journal",
            PublicationType::Journal,
        ));
        assert_eq!(
            publication_display_type(&literature),
            Some(PublicationType::Journal)
        );
        assert_eq!(
            literature.publication.as_ref().unwrap().publication_type,
            PublicationType::Journal
        );
        literature.publication.as_mut().unwrap().publication_type = PublicationType::Conference;
        assert_eq!(
            publication_display_type(&literature),
            Some(PublicationType::Conference)
        );
    }
}
