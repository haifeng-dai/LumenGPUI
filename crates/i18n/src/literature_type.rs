use crate::{I18nKey, Language, t};
use models::{Literature, LiteratureType, PublicationType};

pub fn publication_name_key(kind: Option<&PublicationType>) -> I18nKey {
    match kind {
        Some(PublicationType::Journal) => I18nKey::PublicationJournalName,
        Some(PublicationType::Conference | PublicationType::Proceedings) => {
            I18nKey::PublicationConferenceName
        }
        Some(PublicationType::Book | PublicationType::BookPart | PublicationType::BookChapter) => {
            I18nKey::PublicationBookName
        }
        _ => I18nKey::PublicationGenericName,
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
    literature.publication.as_ref().map(|p| p.publication_type)
}

pub fn publication_type_label(kind: PublicationType, language: Language) -> String {
    let key = match kind {
        PublicationType::Journal => I18nKey::TypeArticle,
        PublicationType::Conference => I18nKey::TypeConference,
        PublicationType::Book => I18nKey::TypeBook,
        PublicationType::BookChapter => I18nKey::TypeInCollection,
        PublicationType::BookPart => I18nKey::TypeInBook,
        PublicationType::Proceedings => I18nKey::TypeProceedings,
        PublicationType::Booklet => I18nKey::TypeBooklet,
        PublicationType::Manual => I18nKey::TypeManual,
        PublicationType::MastersThesis => I18nKey::TypeMastersThesis,
        PublicationType::PhdThesis => I18nKey::TypePhdThesis,
        PublicationType::TechnicalReport => I18nKey::TypeTechnicalReport,
        PublicationType::Unpublished => I18nKey::TypeUnpublished,
        PublicationType::Preprint => I18nKey::TypePreprint,
        PublicationType::Webpage => I18nKey::TypeWebpage,
        PublicationType::Other | PublicationType::Unknown => I18nKey::TypeOther,
    };
    t(key, language).to_owned()
}

pub fn literature_type_label(literature: &Literature, language: Language) -> String {
    if let Some(publication) = &literature.publication {
        return publication_type_label(publication.publication_type, language);
    }
    t(I18nKey::TypeOther, language).to_owned()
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
    fn publication_types_have_labels_and_stable_values() {
        for kind in PublicationType::ALL {
            assert!(!publication_type_label(kind, Language::ZhCn).is_empty());
            assert_eq!(kind.to_string().parse::<PublicationType>().unwrap(), kind);
        }
    }

    #[test]
    fn inconsistent_publication_uses_generic_labels_without_changing_data() {
        let mut literature = models::constructors::create_literature("id", "Title");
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
