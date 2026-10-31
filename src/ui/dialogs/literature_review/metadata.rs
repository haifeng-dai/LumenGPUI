use super::fields::ComparisonField;
use i18n::{I18nKey, Language, t};
use models::Literature;
use parser::normalize::{author_full_name, author_identity_key};
use std::collections::BTreeSet;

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
    let type_identity = |lit: &Literature| {
        lit.bibtex_data
            .as_ref()
            .map(|data| {
                (
                    data.entry_type.clone(),
                    data.legacy_type
                        .as_ref()
                        .filter(|kind| {
                            data.entry_type.is_none()
                                || matches!(kind.as_str(), "preprint" | "webpage")
                        })
                        .cloned(),
                )
            })
            .unwrap_or((None, Some(lit.literature_type.as_str().into())))
    };
    rows.push(ComparisonField {
        key: "type".into(),
        label: t(I18nKey::Type, lang).into(),
        left: i18n::literature_type::literature_type_label(left, lang),
        right: i18n::literature_type::literature_type_label(right, lang),
        different: type_identity(left) != type_identity(right),
        choice: Some(false),
    });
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
    let author_flags = |lit: &Literature| {
        parser::institutional_author_flags(lit).unwrap_or_else(|| vec![false; lit.authors.len()])
    };
    let left_flags = author_flags(left);
    let right_flags = author_flags(right);
    let display_authors = |lit: &Literature, flags: &[bool]| {
        lit.authors
            .iter()
            .zip(flags)
            .map(|(author, organization)| {
                let name = author_full_name(author);
                if *organization {
                    format!("{} ({})", name, t(I18nKey::ReviewOrganization, lang))
                } else {
                    name
                }
            })
            .collect::<Vec<_>>()
            .join("; ")
    };
    rows.push(ComparisonField {
        key: "authors".into(),
        label: t(I18nKey::Authors, lang).to_string(),
        left: display_authors(left, &left_flags),
        right: display_authors(right, &right_flags),
        different: left_author_keys != right_author_keys || left_flags != right_flags,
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
    let publisher = |lit: &Literature| lit.publisher().cloned();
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
    let left_kind = i18n::literature_type::publication_display_type(left);
    let right_kind = i18n::literature_type::publication_display_type(right);
    if let Some(row) = rows.iter_mut().find(|row| row.key == "publication") {
        let common_kind = if left_kind == right_kind {
            left_kind.as_ref()
        } else {
            None
        };
        row.label = t(
            i18n::literature_type::publication_name_key(common_kind),
            lang,
        )
        .to_owned();
        let abbreviation = |lit: &Literature| {
            lit.publication
                .as_ref()
                .and_then(|p| normalize_optional_text(p.abbreviation.clone()))
        };
        let (a, b) = (abbreviation(left), abbreviation(right));
        row.different |= a != b;
        if a.is_some() || b.is_some() {
            let label = t(
                i18n::literature_type::publication_abbreviation_key(common_kind),
                lang,
            );
            if let Some(a) = a {
                row.left = format!("{}\n{label}: {a}", row.left);
            }
            if let Some(b) = b {
                row.right = format!("{}\n{label}: {b}", row.right);
            }
        }
    }
    if left
        .publication
        .as_ref()
        .map(|publication| &publication.publication_type)
        != right
            .publication
            .as_ref()
            .map(|publication| &publication.publication_type)
        && let Some(row) = rows.iter_mut().find(|row| row.key == "publication")
    {
        row.different = true;
        if let Some(publication) = left.publication.as_ref() {
            row.left = format!(
                "{} ({})",
                row.left,
                t(
                    i18n::literature_type::publication_name_key(Some(
                        &publication.publication_type
                    )),
                    lang
                )
            );
        }
        if let Some(publication) = right.publication.as_ref() {
            row.right = format!(
                "{} ({})",
                row.right,
                t(
                    i18n::literature_type::publication_name_key(Some(
                        &publication.publication_type
                    )),
                    lang
                )
            );
        }
    }
    append_bibtex_fields(&mut rows, left, right, lang);
    rows
}

fn append_bibtex_fields(
    rows: &mut Vec<ComparisonField>,
    left: &Literature,
    right: &Literature,
    lang: Language,
) {
    let left_data = left.bibtex_data.as_ref();
    let right_data = right.bibtex_data.as_ref();
    let display_editors = |data: Option<&models::BibtexData>| {
        data.map(|data| {
            data.editors
                .iter()
                .map(|editor| match editor {
                    models::BibtexEditor::Person {
                        family,
                        given,
                        middle,
                        prefix,
                        suffix,
                        ..
                    } => [
                        given.as_deref(),
                        middle.as_deref(),
                        prefix.as_deref(),
                        Some(family.as_str()),
                        suffix.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .filter(|value| !value.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
                    models::BibtexEditor::Organization { name, .. } => {
                        format!("{} ({})", name, t(I18nKey::ReviewOrganization, lang))
                    }
                    models::BibtexEditor::Unresolved { source } => source.clone(),
                })
                .collect::<Vec<_>>()
                .join("; ")
        })
        .unwrap_or_default()
    };
    let mut add = |key: String, label: String, a: String, b: String| {
        if !a.is_empty() || !b.is_empty() {
            let choice = Some(a.is_empty() && !b.is_empty());
            rows.push(ComparisonField {
                key,
                label,
                different: a != b,
                left: a,
                right: b,
                choice,
            });
        }
    };
    let provenance = |data: Option<&models::BibtexData>| {
        data.and_then(|data| data.source.as_ref())
            .cloned()
            .and_then(|mut source| {
                source.original_booktitle = None;
                source.retained_fields.clear();
                (source.citation_key.is_some()
                    || !source.expressions.is_empty()
                    || !source.macros.is_empty()
                    || !source.references.is_empty()
                    || source.author_identity.is_some())
                .then_some(source)
            })
    };
    let left_provenance = provenance(left_data);
    let right_provenance = provenance(right_data);
    let display_provenance = |source: Option<&models::BibtexSource>| -> String {
        let Some(source) = source else {
            return String::new();
        };
        let mut lines = Vec::new();
        if let Some(key) = &source.citation_key {
            lines.push(format!("key: {key}"));
        }
        lines.extend(
            source
                .expressions
                .iter()
                .map(|(name, value)| format!("{name} = {}", value.expression)),
        );
        lines.extend(
            source
                .macros
                .iter()
                .map(|(name, value)| format!("@string {name} = {value}")),
        );
        lines.extend(
            source
                .references
                .iter()
                .map(|(name, value)| format!("{name} = {value}")),
        );
        if lines.is_empty() && source.author_identity.is_some() {
            lines.push("author".into());
        }
        lines.join("\n")
    };
    add(
        "bibtex:provenance".into(),
        t(I18nKey::ReviewBibtexSource, lang).into(),
        display_provenance(left_provenance.as_ref()),
        display_provenance(right_provenance.as_ref()),
    );
    add(
        "bibtex:editors".into(),
        t(I18nKey::ReviewBibtexEditor, lang).into(),
        display_editors(left_data),
        display_editors(right_data),
    );
    let original = |data: Option<&models::BibtexData>| {
        data.and_then(|data| data.source.as_ref())
            .and_then(|source| source.original_booktitle.clone())
            .unwrap_or_default()
    };
    add(
        "bibtex:original_booktitle".into(),
        t(I18nKey::ReviewOriginalBooktitle, lang).into(),
        original(left_data),
        original(right_data),
    );
    for group in ["value", "retained"] {
        let names = [left_data, right_data]
            .into_iter()
            .flatten()
            .flat_map(|data| match group {
                "value" => data
                    .fields
                    .keys()
                    .chain(data.unknown_fields.keys())
                    .cloned()
                    .collect::<Vec<_>>(),
                _ => data
                    .source
                    .as_ref()
                    .map(|source| source.retained_fields.keys().cloned().collect())
                    .unwrap_or_default(),
            })
            .map(|name| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        for name in names {
            if group == "value" && name == "publisher" {
                continue;
            }
            let value = |data: Option<&models::BibtexData>| -> String {
                let Some(data) = data else {
                    return String::new();
                };
                match group {
                    "value" => data
                        .fields
                        .iter()
                        .find(|(key, _)| key.eq_ignore_ascii_case(&name))
                        .map(|(_, value)| value.clone())
                        .or_else(|| {
                            data.unknown_fields
                                .iter()
                                .find(|(key, _)| key.eq_ignore_ascii_case(&name))
                                .map(|(_, value)| value.value.clone())
                        }),
                    _ => data.source.as_ref().and_then(|source| {
                        source
                            .retained_fields
                            .iter()
                            .find(|(key, _)| key.eq_ignore_ascii_case(&name))
                            .map(|(_, value)| value.clone())
                    }),
                }
                .unwrap_or_default()
            };
            add(
                format!("bibtex:{group}:{name}"),
                format!("BibTeX · {name}"),
                value(left_data),
                value(right_data),
            );
        }
    }
    if let Some(row) = rows.iter_mut().find(|row| row.key == "bibtex:provenance") {
        row.different = left_provenance != right_provenance;
    }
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
            "type" => {
                result.literature_type = source.literature_type.clone();
                if let Some(source_data) = source.bibtex_data.as_ref() {
                    if let Some(data) = result.bibtex_data.as_mut() {
                        data.entry_type = source_data.entry_type.clone();
                        data.legacy_type = source_data.legacy_type.clone();
                        data.type_certainty = source_data.type_certainty.clone();
                    } else {
                        let mut data =
                            models::BibtexData::from_legacy_type(result.literature_type.as_str());
                        data.entry_type = source_data.entry_type.clone();
                        data.legacy_type = source_data.legacy_type.clone();
                        data.type_certainty = source_data.type_certainty.clone();
                        if let Some(publisher) = result
                            .publication
                            .as_ref()
                            .and_then(|p| p.publisher.as_ref())
                        {
                            data.fields.insert("publisher".into(), publisher.clone());
                        }
                        result.bibtex_data = Some(data);
                    }
                } else if let Some(data) = result.bibtex_data.as_mut() {
                    let replacement =
                        models::BibtexData::from_legacy_type(source.literature_type.as_str());
                    data.entry_type = replacement.entry_type;
                    data.legacy_type = replacement.legacy_type;
                    data.type_certainty = replacement.type_certainty;
                }
            }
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
                let value = normalize_optional_text(source.publisher().cloned());
                let kind = result.literature_type.as_str();
                let data = result
                    .bibtex_data
                    .get_or_insert_with(|| models::BibtexData::from_legacy_type(kind));
                data.set_publisher(value);
            }
            "abstract" => {
                result.abstract_text = normalize_optional_text(source.abstract_text.clone());
            }
            "doi" => result.doi = normalize_optional_text(source.doi.clone()),
            "arxiv" => result.arxiv_id = normalize_optional_text(source.arxiv_id.clone()),
            "url" => result.url = normalize_optional_text(source.url.clone()),
            key if key.starts_with("bibtex:") => apply_bibtex_field(&mut result, source, key),
            _ => unreachable!("unknown metadata field"),
        }
    }
    if let Some(field) = fields
        .iter()
        .find(|field| field.key == "authors" && field.different)
    {
        let source = if field.choice == Some(true) {
            right
        } else {
            left
        };
        let selected_source = source
            .bibtex_data
            .as_ref()
            .and_then(|data| data.source.as_ref());
        if let Some(data) = result.bibtex_data.as_mut() {
            let target = data.source.get_or_insert_with(Default::default);
            target.author_identity =
                selected_source.and_then(|source| source.author_identity.clone());
            target
                .expressions
                .retain(|name, _| !name.eq_ignore_ascii_case("author"));
            if let Some((name, expression)) = selected_source.and_then(|source| {
                source
                    .expressions
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("author"))
            }) {
                target.expressions.insert(name.clone(), expression.clone());
            }
        }
    }
    result
}

fn apply_bibtex_field(result: &mut Literature, source: &Literature, key: &str) {
    let selected = source.bibtex_data.as_ref();
    let legacy = result.literature_type.as_str();
    let target = result
        .bibtex_data
        .get_or_insert_with(|| models::BibtexData::from_legacy_type(legacy));
    if key == "bibtex:provenance" {
        let previous = target.source.take().unwrap_or_default();
        let mut chosen = selected
            .and_then(|data| data.source.clone())
            .unwrap_or_default();
        chosen.original_booktitle = previous.original_booktitle;
        chosen.retained_fields = previous.retained_fields;
        target.source = Some(chosen);
    } else if key == "bibtex:editors" {
        target.editors = selected
            .map(|data| data.editors.clone())
            .unwrap_or_default();
    } else if key == "bibtex:original_booktitle" {
        let value = selected
            .and_then(|data| data.source.as_ref())
            .and_then(|source| source.original_booktitle.clone());
        target
            .source
            .get_or_insert_with(Default::default)
            .original_booktitle = value;
    } else if let Some((group, name)) = key
        .strip_prefix("bibtex:")
        .and_then(|rest| rest.split_once(':'))
    {
        match group {
            "value" => {
                target
                    .fields
                    .retain(|field, _| !field.eq_ignore_ascii_case(name));
                target
                    .unknown_fields
                    .retain(|field, _| !field.eq_ignore_ascii_case(name));
                if let Some((field, value)) = selected.and_then(|data| {
                    data.fields
                        .iter()
                        .find(|(field, _)| field.eq_ignore_ascii_case(name))
                }) {
                    target.fields.insert(field.clone(), value.clone());
                } else if let Some((field, value)) = selected.and_then(|data| {
                    data.unknown_fields
                        .iter()
                        .find(|(field, _)| field.eq_ignore_ascii_case(name))
                }) {
                    target.unknown_fields.insert(field.clone(), value.clone());
                }
            }
            "retained" => {
                let target_source = target.source.get_or_insert_with(Default::default);
                target_source
                    .retained_fields
                    .retain(|field, _| !field.eq_ignore_ascii_case(name));
                if let Some((field, value)) = selected
                    .and_then(|data| data.source.as_ref())
                    .and_then(|source| {
                        source
                            .retained_fields
                            .iter()
                            .find(|(field, _)| field.eq_ignore_ascii_case(name))
                    })
                {
                    target_source
                        .retained_fields
                        .insert(field.clone(), value.clone());
                }
            }
            _ => return,
        }
        if let Some(source) = target.source.as_mut() {
            source.invalidate(name);
        }
    }
    if key == "bibtex:editors"
        && let Some(source) = target.source.as_mut()
    {
        source.invalidate("editor");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{LiteratureType, constructors::create_literature};

    #[test]
    fn publication_abbreviation_is_visible_and_compared_with_its_shared_publication() {
        let mut left = create_literature("left", "Paper", LiteratureType::Conference);
        let mut venue = models::constructors::create_publication(
            "Test Conference",
            models::PublicationType::Conference,
        );
        venue.abbreviation = Some("TC".into());
        left.publication = Some(venue);
        let mut right = left.clone();
        right.publication.as_mut().unwrap().abbreviation = Some("TEST".into());
        let rows = fields(&left, &right, Language::ZhCn);
        let row = rows.iter().find(|row| row.key == "publication").unwrap();
        assert!(row.different);
        assert!(row.left.contains("TC"));
        assert!(row.right.contains("TEST"));
    }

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
        let merged = apply(&left, &right, &rows);
        assert_eq!(
            merged.publisher().map(String::as_str),
            Some("Fetched publisher")
        );
        assert_eq!(
            merged.publication.unwrap().publisher.as_deref(),
            Some("Local publisher")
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

    #[test]
    fn comparison_preserves_single_sided_bibtex_fields_and_allows_conflict_selection() {
        let mut left = create_literature("left", "Title", LiteratureType::Thesis);
        let mut left_data = models::BibtexData::from_legacy_type("thesis");
        left_data.entry_type = Some("mastersthesis".into());
        left_data.fields.insert("note".into(), "Local".into());
        left.bibtex_data = Some(left_data);
        let mut right = create_literature("right", "Title", LiteratureType::Thesis);
        let mut right_data = models::BibtexData::from_legacy_type("thesis");
        right_data.entry_type = Some("phdthesis".into());
        right_data.fields.insert("note".into(), "Remote".into());
        right_data.unknown_fields.insert(
            "custom".into(),
            models::BibtexUnknownField {
                value: "Retain".into(),
            },
        );
        right_data.editors.push(models::BibtexEditor::Organization {
            name: "Society".into(),
            source: None,
        });
        right_data.source = Some(models::BibtexSource {
            original_booktitle: Some("Original".into()),
            citation_key: Some("source-key".into()),
            ..Default::default()
        });
        right.bibtex_data = Some(right_data);

        let mut rows = fields(&left, &right, Language::En);
        assert!(rows.iter().find(|row| row.key == "type").unwrap().different);
        let merged = apply_to(&left, &left, &right, &rows);
        let data = merged.bibtex_data.as_ref().unwrap();
        assert_eq!(data.entry_type.as_deref(), Some("mastersthesis"));
        assert_eq!(data.fields["note"], "Local");
        assert_eq!(data.unknown_fields["custom"].value, "Retain");
        assert_eq!(data.editors.len(), 1);
        assert_eq!(
            data.source.as_ref().unwrap().original_booktitle.as_deref(),
            Some("Original")
        );
        assert_eq!(
            data.source.as_ref().unwrap().citation_key.as_deref(),
            Some("source-key")
        );
        rows.iter_mut()
            .find(|row| row.key == "type")
            .unwrap()
            .choice = Some(true);
        rows.iter_mut()
            .find(|row| row.key == "bibtex:value:note")
            .unwrap()
            .choice = Some(true);
        let selected = apply_to(&left, &left, &right, &rows);
        let data = selected.bibtex_data.unwrap();
        assert_eq!(data.entry_type.as_deref(), Some("phdthesis"));
        assert_eq!(data.fields["note"], "Remote");
        assert_eq!(selected.literature_type, LiteratureType::Thesis);
    }

    #[test]
    fn selected_institutional_author_survives_save_and_bibtex_export() {
        use parser::export::{BibTeXExporter, Exporter};
        use std::sync::Arc;
        let db = Arc::new(database::Database::new(":memory:").unwrap());
        let service = services::library::LiteratureService::new();
        let left = parser::BibTeXParser::parse(
            "@article{left, title={Paper}, author={Test Research Society}}",
        )
        .unwrap()
        .remove(0);
        let right = parser::BibTeXParser::parse(
            "@article{right, title={Paper}, author={{Test Research Society}}}",
        )
        .unwrap()
        .remove(0);
        service
            .save_literature(db.clone(), Arc::new(|| {}), left.clone())
            .unwrap();
        let left = db.get_literature(&left.id).unwrap().unwrap();
        let mut rows = fields(&left, &right, Language::En);
        assert!(
            rows.iter()
                .find(|row| row.key == "authors")
                .unwrap()
                .different
        );
        assert!(
            rows.iter()
                .find(|row| row.key == "authors")
                .unwrap()
                .right
                .contains("Organization")
        );
        rows.iter_mut()
            .find(|row| row.key == "authors")
            .unwrap()
            .choice = Some(true);
        let merged = apply(&left, &right, &rows);
        service
            .save_literature(db.clone(), Arc::new(|| {}), merged)
            .unwrap();
        let saved = db.get_literature(&left.id).unwrap().unwrap();
        let output = BibTeXExporter.export_to_string(&[saved], false).unwrap();
        assert!(
            output.contains("author = {{Test Research Society}}"),
            "{output}"
        );
    }

    #[test]
    fn comparison_resolves_standard_and_unknown_field_name_collisions() {
        let mut left = create_literature("left", "Title", LiteratureType::Book);
        let mut left_data = models::BibtexData::from_legacy_type("book");
        left_data.fields.insert("isbn".into(), "first".into());
        left.bibtex_data = Some(left_data);
        let mut right = left.clone();
        let right_data = right.bibtex_data.as_mut().unwrap();
        right_data.fields.remove("isbn");
        right_data.unknown_fields.insert(
            "ISBN".into(),
            models::BibtexUnknownField {
                value: "second".into(),
            },
        );
        let mut rows = fields(&left, &right, Language::En);
        rows.iter_mut()
            .find(|row| row.key == "bibtex:value:isbn")
            .unwrap()
            .choice = Some(true);
        let merged = apply(&left, &right, &rows);
        let data = merged.bibtex_data.unwrap();
        assert!(data.validate().is_ok());
        assert!(!data.fields.contains_key("isbn"));
        assert_eq!(data.unknown_fields["ISBN"].value, "second");
    }

    #[test]
    fn imported_edited_compared_and_merged_records_export_after_restart() {
        use parser::export::{BibTeXExporter, Exporter};
        use std::{collections::HashSet, sync::Arc};

        let root = std::env::temp_dir().join(format!("lumen-bibtex-e2e-{}", uuid::Uuid::new_v4()));
        let mut config = services::config::default_app_config();
        config.base_dir = root.join("config");
        config.attachment_path = root.join("attachments");
        config.database.use_remote = false;
        config.webdav.enabled = false;
        config.google_drive.enabled = false;
        let open = || {
            let state = Arc::new(database::state::LocalStateManager::new(
                config.base_dir.clone(),
            ));
            state.init().unwrap();
            services::app::MainApp::new(config.clone(), state, models::AppUiState::default()).0
        };
        let app = open();
        let records = parser::BibTeXParser::parse(r#"
            @inproceedings{first, title={{GPU} Study}, author={{Research Society} and Doe, Jane}, booktitle={Proceedings of the 42nd Test Conference}, year={2025}, month=aug, pages={1--9}, note={Before}}
            @inproceedings{second, title={{GPU} Study}, author={{Research Society} and Doe, Jane}, editor={{Editors Society}}, booktitle={Proceedings of the 43rd Test Conference}, year={2025}, month=aug, pages={1--9}, note={Selected}, customField={Retained}, doi={10.1234/example}, url={https://example.org/paper}}
        "#).unwrap();
        for item in &records {
            app.db.insert_literature(item).unwrap();
        }
        let master_id = records[0].id.clone();
        let source_id = records[1].id.clone();
        drop(app);

        let app = open();
        let mut master = app.literature_for_review(&master_id).unwrap();
        master.title = "Edited {GPU} Study".into();
        app.db.insert_literature(&master).unwrap();
        let master = app.literature_for_review(&master_id).unwrap();
        let source = app.literature_for_review(&source_id).unwrap();
        let mut rows = fields(&master, &source, Language::En);
        for key in [
            "bibtex:value:note",
            "bibtex:original_booktitle",
            "doi",
            "url",
        ] {
            rows.iter_mut().find(|row| row.key == key).unwrap().choice = Some(true);
        }
        let merged = apply(&master, &source, &rows);
        app.merge_duplicate_literature(&master, &source, merged, &HashSet::new())
            .unwrap();
        drop(app);
        let app = open();
        let result = app.literature_for_review(&master_id).unwrap();
        let data = result.bibtex_data.as_ref().unwrap();
        assert_eq!(data.fields["note"], "Selected");
        assert_eq!(data.unknown_fields["customField"].value, "Retained");
        assert_eq!(data.editors.len(), 1);
        assert_eq!(
            data.source.as_ref().unwrap().original_booktitle.as_deref(),
            Some("Proceedings of the 43rd Test Conference")
        );
        let output = BibTeXExporter
            .export_to_string(std::slice::from_ref(&result), false)
            .unwrap();
        assert!(
            output.contains("author = {{Research Society} and Doe, Jane}"),
            "{output}"
        );
        assert!(
            output.contains("booktitle = {Proceedings of the Test Conference}"),
            "{output}"
        );
        let reparsed = parser::BibTeXParser::parse(&output).unwrap().remove(0);
        assert!(output.contains("title = {Edited {GPU} Study}"), "{output}");
        assert_eq!(reparsed.title, "Edited GPU Study");
        assert_eq!(reparsed.year, Some(2025));
        assert_eq!(reparsed.month, Some(8));
        assert_eq!(reparsed.doi.as_deref(), Some("10.1234/example"));
        assert_eq!(reparsed.url.as_deref(), Some("https://example.org/paper"));
        assert_eq!(reparsed.pages, result.pages);
        assert!(output.contains("pages = {1--9}"), "{output}");
        assert_eq!(
            reparsed.bibtex_data.as_ref().unwrap().fields["note"],
            "Selected"
        );
        assert_eq!(
            reparsed.bibtex_data.as_ref().unwrap().unknown_fields["customField"].value,
            "Retained"
        );
        assert_eq!(reparsed.bibtex_data.as_ref().unwrap().editors.len(), 1);
        assert_eq!(reparsed.authors.len(), 2);
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
}
