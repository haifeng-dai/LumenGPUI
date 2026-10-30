use crate::{I18nKey, Language, t};
use models::{Literature, LiteratureType};

/// Show the localized category and the exact BibTeX entry type.
pub fn bibtex_entry_type_label(kind: &str, language: Language) -> String {
    let mut data = models::BibtexData::from_legacy_type("other");
    data.entry_type = Some(kind.to_owned());
    format!(
        "{} · @{kind}",
        t(data.legacy_projection().i18n_key(), language)
    )
}

pub fn literature_type_label(literature: &Literature, language: Language) -> String {
    let legacy = t(literature.literature_type.i18n_key(), language);
    let Some(data) = literature.bibtex_data.as_ref() else {
        return legacy.to_owned();
    };
    if matches!(data.legacy_type.as_deref(), Some("preprint" | "webpage")) {
        return data
            .entry_type
            .as_deref()
            .map_or_else(|| legacy.to_owned(), |kind| format!("{legacy} · @{kind}"));
    }
    match data.entry_type.as_deref() {
        Some(kind) if matches!(data.type_certainty.as_deref(), Some("source" | "user")) => {
            bibtex_entry_type_label(kind, language)
        }
        Some(kind) => format!("{legacy} (@{kind}?)"),
        None => data
            .legacy_type
            .as_deref()
            .filter(|kind| LiteratureType::from_str(kind).is_none())
            .map_or_else(|| legacy.to_owned(), |kind| format!("{legacy} ({kind})")),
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
