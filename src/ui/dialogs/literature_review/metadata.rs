use super::fields::ComparisonField;
use i18n::{I18nKey, Language, LiteratureTypeExt, t};
use models::Literature;
use parser::normalize::{author_full_name, author_identity_key};

fn normalize_optional_text(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.trim().is_empty())
}

/// Compare business values, not IDs or the metadata fetcher's recommendations.
pub(super) fn fields(
    left: &Literature,
    right: &Literature,
    lang: Language,
) -> Vec<ComparisonField> {
    let mut rows = Vec::new();
    macro_rules! row {
        ($key:literal, $label:ident, $left:expr, $right:expr, $fmt:expr) => {{
            let (a, b) = ($left, $right);
            rows.push(ComparisonField {
                key: $key.into(),
                label: t(I18nKey::$label, lang).to_string(),
                left: ($fmt)(a),
                right: ($fmt)(b),
                different: a != b,
                choice: Some(false),
            });
        }};
    }
    row!(
        "type",
        Type,
        &left.literature_type,
        &right.literature_type,
        |v: &models::LiteratureType| t(v.i18n_key(), lang).to_string()
    );
    row!("title", Title, &left.title, &right.title, |v: &String| v
        .clone());
    let left_author_keys = left
        .authors
        .iter()
        .map(author_identity_key)
        .collect::<Vec<_>>();
    let right_author_keys = right
        .authors
        .iter()
        .map(author_identity_key)
        .collect::<Vec<_>>();
    rows.push(ComparisonField {
        key: "authors".into(),
        label: t(I18nKey::Authors, lang).to_string(),
        left: left
            .authors
            .iter()
            .map(author_full_name)
            .collect::<Vec<_>>()
            .join("; "),
        right: right
            .authors
            .iter()
            .map(author_full_name)
            .collect::<Vec<_>>()
            .join("; "),
        different: left_author_keys != right_author_keys,
        choice: Some(false),
    });
    for (key, label, a, b) in [
        (
            "year",
            t(I18nKey::Year, lang).to_string(),
            left.year,
            right.year,
        ),
        (
            "month",
            t(I18nKey::Month, lang).to_string(),
            left.month,
            right.month,
        ),
        (
            "day",
            t(I18nKey::Day, lang).to_string(),
            left.day,
            right.day,
        ),
    ] {
        rows.push(ComparisonField {
            key: key.into(),
            label,
            left: a.map(|n| n.to_string()).unwrap_or_default(),
            right: b.map(|n| n.to_string()).unwrap_or_default(),
            different: a != b,
            choice: Some(false),
        });
    }
    let publication = |lit: &Literature| lit.publication.as_ref().map(|p| p.name.clone());
    let publisher = |lit: &Literature| lit.publication.as_ref().and_then(|p| p.publisher.clone());
    for (key, label, a, b) in [
        (
            "publication",
            t(I18nKey::Publication, lang).to_string(),
            publication(left),
            publication(right),
        ),
        (
            "volume",
            t(I18nKey::Volume, lang).to_string(),
            left.volume.clone(),
            right.volume.clone(),
        ),
        (
            "issue",
            t(I18nKey::Issue, lang).to_string(),
            left.issue.clone(),
            right.issue.clone(),
        ),
        (
            "pages",
            t(I18nKey::Pages, lang).to_string(),
            left.pages.clone(),
            right.pages.clone(),
        ),
        (
            "publisher",
            t(I18nKey::Publisher, lang).to_string(),
            publisher(left),
            publisher(right),
        ),
        (
            "abstract",
            t(I18nKey::Abstract, lang).to_string(),
            left.abstract_text.clone(),
            right.abstract_text.clone(),
        ),
        (
            "doi",
            t(I18nKey::Doi, lang).to_string(),
            left.doi.clone(),
            right.doi.clone(),
        ),
        (
            "arxiv",
            "arXiv".to_string(),
            left.arxiv_id.clone(),
            right.arxiv_id.clone(),
        ),
        (
            "url",
            t(I18nKey::Url, lang).to_string(),
            left.url.clone(),
            right.url.clone(),
        ),
    ] {
        let (a, b) = (normalize_optional_text(a), normalize_optional_text(b));
        let different = a != b;
        rows.push(ComparisonField {
            key: key.into(),
            label,
            left: a.unwrap_or_default(),
            right: b.unwrap_or_default(),
            different,
            choice: Some(false),
        });
    }
    rows
}

/// Apply only explicitly chosen fields; local identity and associations stay local.
pub(super) fn apply(
    left: &Literature,
    right: &Literature,
    fields: &[ComparisonField],
) -> Literature {
    apply_to(left, left, right, fields)
}

pub(super) fn apply_to(
    base: &Literature,
    left: &Literature,
    right: &Literature,
    fields: &[ComparisonField],
) -> Literature {
    let mut result = base.clone();
    result.volume = normalize_optional_text(result.volume);
    result.issue = normalize_optional_text(result.issue);
    result.pages = normalize_optional_text(result.pages);
    result.abstract_text = normalize_optional_text(result.abstract_text);
    result.doi = normalize_optional_text(result.doi);
    result.arxiv_id = normalize_optional_text(result.arxiv_id);
    result.url = normalize_optional_text(result.url);
    if let Some(publication) = result.publication.as_mut() {
        publication.publisher = normalize_optional_text(publication.publisher.take());
    }

    for field in fields.iter().filter(|f| f.different) {
        let source = if field.choice == Some(true) {
            right
        } else {
            left
        };
        match field.key.as_str() {
            "type" => result.literature_type = source.literature_type.clone(),
            "title" => result.title = source.title.clone(),
            "authors" => result.authors = source.authors.clone(),
            "year" => result.year = source.year,
            "month" => result.month = source.month,
            "day" => result.day = source.day,
            "publication" => {
                let publisher = left.publication.as_ref().and_then(|p| p.publisher.clone());
                result.publication = source.publication.clone();
                if let Some(publication) = result.publication.as_mut() {
                    publication.publisher = publisher;
                }
            }
            "volume" => result.volume = normalize_optional_text(source.volume.clone()),
            "issue" => result.issue = normalize_optional_text(source.issue.clone()),
            "pages" => result.pages = normalize_optional_text(source.pages.clone()),
            "publisher" => {
                let value = normalize_optional_text(
                    source
                        .publication
                        .as_ref()
                        .and_then(|p| p.publisher.clone()),
                );
                if let Some(publication) = result.publication.as_mut() {
                    publication.publisher = value;
                } else if value.is_some() {
                    let mut publication = models::constructors::create_publication(
                        String::new(),
                        models::PublicationType::Journal,
                    );
                    publication.publisher = value;
                    result.publication = Some(publication);
                }
            }
            "abstract" => {
                result.abstract_text = normalize_optional_text(source.abstract_text.clone());
            }
            "doi" => result.doi = normalize_optional_text(source.doi.clone()),
            "arxiv" => result.arxiv_id = normalize_optional_text(source.arxiv_id.clone()),
            "url" => result.url = normalize_optional_text(source.url.clone()),
            _ => unreachable!("unknown metadata field"),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{LiteratureType, constructors::create_literature};

    #[test]
    fn empty_values_and_shorter_abstracts_are_differences_but_never_implicitly_applied() {
        let mut left = create_literature("local", "Local title", LiteratureType::Article);
        left.abstract_text = Some("Long local abstract".into());
        left.doi = Some("local-doi".into());
        let mut right = create_literature("fetched", "Fetched title", LiteratureType::Article);
        right.abstract_text = Some("Short".into());
        let mut rows = fields(&left, &right, Language::En);
        assert!(rows.iter().any(|r| r.key == "doi" && r.different));
        assert!(rows.iter().any(|r| r.key == "abstract" && r.different));
        assert_eq!(apply(&left, &right, &rows), left);
        rows.iter_mut().find(|r| r.key == "doi").unwrap().choice = Some(true);
        let merged = apply(&left, &right, &rows);
        assert_eq!(merged.doi, None);
        assert_eq!(merged.id, left.id);
        assert_eq!(merged.title, left.title);
        assert_eq!(merged.abstract_text, left.abstract_text);
    }

    #[test]
    fn choosing_a_publication_does_not_choose_its_publisher() {
        let mut left = create_literature("local", "Title", LiteratureType::Article);
        let mut local = models::constructors::create_publication(
            "Local journal",
            models::PublicationType::Journal,
        );
        local.publisher = Some("Local publisher".into());
        left.publication = Some(local);
        let mut right = left.clone();
        right.publication.as_mut().unwrap().name = "Fetched journal".into();
        right.publication.as_mut().unwrap().publisher = Some("Fetched publisher".into());
        let mut rows = fields(&left, &right, Language::En);
        rows.iter_mut()
            .find(|r| r.key == "publication")
            .unwrap()
            .choice = Some(true);
        let merged = apply(&left, &right, &rows);
        let publication = merged.publication.unwrap();
        assert_eq!(publication.name, "Fetched journal");
        assert_eq!(publication.publisher.as_deref(), Some("Local publisher"));
        rows.iter_mut()
            .find(|r| r.key == "publisher")
            .unwrap()
            .choice = Some(true);
        assert_eq!(
            apply(&left, &right, &rows)
                .publication
                .unwrap()
                .publisher
                .as_deref(),
            Some("Fetched publisher")
        );
    }

    #[test]
    fn author_identity_is_not_a_display_difference_but_order_is() {
        let mut left = create_literature("local", "Title", LiteratureType::Article);
        left.authors
            .push(models::constructors::create_author("Last", "First"));
        let mut right = left.clone();
        right.authors[0].id = "different-device-id".into();
        assert!(
            !fields(&left, &right, Language::En)
                .iter()
                .find(|r| r.key == "authors")
                .unwrap()
                .different
        );
        left.authors
            .push(models::constructors::create_author("Other", "Name"));
        right.authors = left.authors.clone();
        right.authors.swap(0, 1);
        assert!(
            fields(&left, &right, Language::En)
                .iter()
                .find(|r| r.key == "authors")
                .unwrap()
                .different
        );
    }
}
