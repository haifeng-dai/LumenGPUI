use super::bibtex_safety as safety;
use crate::bibtex::{authors_fingerprint, editors_fingerprint, fingerprint, month_name};
use crate::text;
use crate::{MetadataParser, normalize};
use anyhow::{Result, anyhow};
use biblatex::{ChunksExt, DateValue, Entry, EntryType, PermissiveType};
use log::{debug, error, info, warn};
use models::constructors::*;
use models::{
    BibtexData, BibtexEditor, BibtexExpression, BibtexSource, BibtexUnknownField, Literature,
    LiteratureType, PublicationType,
};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use uuid::Uuid;

static ARXIV_ID_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d{4}\.\d{4,5}(?:v\d+)?|[a-z-]+/\d{7})").unwrap());

pub struct BibTeXParser;

impl MetadataParser for BibTeXParser {
    fn source_id(&self) -> &'static str {
        "BibTeX"
    }

    async fn parse(&self, input: &str) -> Result<Vec<Literature>> {
        Self::parse(input)
    }
}

impl BibTeXParser {
    pub fn parse(content: &str) -> Result<Vec<Literature>> {
        info!(
            "解析器: [BibTeX] 正在解析内容, 长度: {} 字符",
            content.len()
        );
        let safe = safety::parse(content).map_err(|error| {
            error!("解析器: [BibTeX] 安全检查或解析失败: {error:#}");
            error
        })?;
        let mut results = Vec::new();
        for entry in safe.bibliography.iter() {
            if entry.entry_type == EntryType::XData {
                continue;
            }
            let source = safe
                .entries
                .get(&entry.key)
                .ok_or_else(|| anyhow!("BibTeX source entry '{}' was not retained", entry.key))?;
            let literature = Self::convert_entry(entry, source)?;
            debug!("解析器: [BibTeX] 成功解析出文献: '{}'", literature.title);
            results.push(literature);
        }
        info!(
            "解析器: [BibTeX] 解析完成，共成功解析出 {} 条文献",
            results.len()
        );
        Ok(results)
    }

    fn convert_entry(entry: &Entry, source: &safety::EntrySource) -> Result<Literature> {
        if !source.references.is_empty() {
            warn!(
                "BibTeX entry '{}' contains crossref/xdata links; supported inherited fields are flattened, while the source links are retained",
                entry.key
            );
        }
        let get_field = |key: &str| -> Option<String> {
            entry.get(key).map(biblatex::ChunksExt::format_verbatim)
        };

        let title_raw = get_field("title").unwrap_or_default();
        let title = text::clean_title(&title_raw);
        let entry_type = match &entry.entry_type {
            EntryType::Unknown(_) => source.kind.clone(),
            _ if source.kind.eq_ignore_ascii_case("conference") => "inproceedings".into(),
            _ => entry.entry_type.to_string(),
        };
        let original_booktitle = (entry.entry_type == EntryType::InProceedings)
            .then(|| get_field("booktitle"))
            .flatten()
            .as_deref()
            .and_then(|booktitle| text::clean_optional_text(Some(booktitle)));
        let mut data = BibtexData::from_legacy_type("other");
        data.entry_type = Some(entry_type.clone());
        data.legacy_type = None;
        data.type_certainty = Some("source".into());
        data.source = Some(BibtexSource {
            citation_key: Some(entry.key.clone()),
            original_booktitle,
            expressions: BTreeMap::new(),
            macros: source.macros.clone(),
            references: source.references.clone(),
            retained_fields: BTreeMap::new(),
            author_identity: None,
        });

        let mut lit = create_literature(
            Uuid::new_v4().to_string(),
            title,
            legacy_type_for_entry(&entry.entry_type),
        );

        if entry.get("author").is_some() {
            let authors = entry
                .get_as::<Vec<biblatex::Person>>("author")
                .map_err(|error| anyhow!("Invalid author field in '{}': {error}", entry.key))?;
            for person in authors {
                let family = [person.prefix.as_str(), person.name.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                lit.authors.push(normalize::create_author_from_given(
                    &text::clean_author_name(&family),
                    &text::clean_author_name(&person.given_name),
                ));
            }
            debug!("解析器: [BibTeX] 解析出 {} 位作者", lit.authors.len());
        }

        if let Some(raw) = source.expressions.get("author") {
            let value = authors_fingerprint(&lit.authors);
            if let Some(source) = data.source.as_mut() {
                source.author_identity = Some(models::BibtexAuthorIdentity {
                    authors_fingerprint: value,
                    expression: raw.expression.clone(),
                    valid: raw.dependencies.is_empty(),
                });
            }
        }

        if entry.get("editor").is_some() {
            let editors = entry
                .get_as::<Vec<biblatex::Person>>("editor")
                .map_err(|error| anyhow!("Invalid editor field in '{}': {error}", entry.key))?;
            data.editors = parse_editors(
                source,
                &editors,
                get_field("editor").as_deref(),
                entry.key.as_str(),
            );
        }

        let parsed_date = parse_entry_date(entry);
        lit.year = parse_year(get_field("year").as_deref())
            .or_else(|| parsed_date.and_then(|date| date.0));
        lit.month = parse_month(get_field("month").as_deref())
            .or_else(|| parsed_date.and_then(|date| date.1));
        lit.day =
            parse_day(get_field("day").as_deref()).or_else(|| parsed_date.and_then(|date| date.2));

        let raw_journal = get_field("journal");
        let raw_booktitle = get_field("booktitle");
        let selected_publication_field = match &entry.entry_type {
            EntryType::Article => Some("journal"),
            EntryType::InProceedings => Some("booktitle"),
            EntryType::InCollection => Some("booktitle"),
            _ => None,
        };
        let selected_publication = match selected_publication_field {
            Some("journal") => raw_journal
                .as_ref()
                .map(|value| (value, PublicationType::Journal)),
            Some("booktitle") if entry.entry_type == EntryType::InProceedings => raw_booktitle
                .as_ref()
                .map(|value| (value, PublicationType::Conference)),
            Some("booktitle") => raw_booktitle
                .as_ref()
                .map(|value| (value, PublicationType::Book)),
            _ => None,
        };
        if raw_journal.is_some() && raw_booktitle.is_some() {
            warn!(
                "BibTeX entry '{}' has both journal and booktitle; both source expressions are retained",
                entry.key
            );
        }
        if raw_journal.is_some() && entry.entry_type != EntryType::Article {
            warn!(
                "BibTeX entry '{}' has a journal field that does not match its entry type; the source field is retained",
                entry.key
            );
        }
        if raw_booktitle.is_some()
            && !matches!(
                entry.entry_type,
                EntryType::InProceedings | EntryType::InCollection
            )
        {
            warn!(
                "BibTeX entry '{}' has a booktitle field that does not match its entry type; the source field is retained",
                entry.key
            );
        }
        if let Some((name, kind)) = selected_publication {
            let name = if entry.entry_type == EntryType::InProceedings {
                text::clean_publication_name(name)
            } else {
                name.clone()
            };
            if let Some(name) = text::clean_optional_text(Some(&name)) {
                lit.publication = Some(create_publication(name, kind));
            }
        }
        if let Some(source_data) = data.source.as_mut() {
            for (field, value) in [
                ("journal", raw_journal.as_deref()),
                ("booktitle", raw_booktitle.as_deref()),
            ] {
                if selected_publication_field != Some(field)
                    && let Some(value) = value
                    && let Some(value) = text::clean_optional_text(Some(value))
                {
                    source_data.retained_fields.insert(field.into(), value);
                }
            }
        }

        lit.volume = text::clean_optional_text(get_field("volume").as_deref());
        lit.issue = text::clean_optional_text(
            get_field("number")
                .as_deref()
                .or(get_field("issue").as_deref()),
        );
        lit.pages = text::clean_optional_page_range(get_field("pages").as_deref());
        lit.doi = text::clean_optional_text(get_field("doi").as_deref());
        lit.url = text::clean_optional_text(get_field("url").as_deref());
        lit.abstract_text = text::clean_optional_text(get_field("abstract").as_deref());
        lit.arxiv_id = text::clean_optional_text(get_field("arxiv_id").as_deref());

        const STANDARD_FIELDS: &[&str] = &[
            "address",
            "annote",
            "archiveprefix",
            "chapter",
            "edition",
            "eprint",
            "howpublished",
            "institution",
            "isbn",
            "issn",
            "key",
            "note",
            "number",
            "organization",
            "primaryclass",
            "publisher",
            "school",
            "series",
            "type",
        ];
        const AUTHORITATIVE_FIELDS: &[&str] = &[
            "abstract",
            "arxiv_id",
            "author",
            "booktitle",
            "crossref",
            "date",
            "day",
            "doi",
            "editor",
            "issue",
            "journal",
            "month",
            "number",
            "pages",
            "title",
            "url",
            "volume",
            "year",
            "xdata",
        ];
        for (name, chunks) in &entry.fields {
            if AUTHORITATIVE_FIELDS.contains(&name.as_str()) {
                continue;
            }
            let value = text::clean_optional_text(Some(&chunks.format_verbatim()));
            let Some(value) = value else { continue };
            if STANDARD_FIELDS.contains(&name.as_str()) {
                let raw_name = source
                    .expressions
                    .get(name)
                    .map_or(name.as_str(), |expression| expression.name.as_str());
                data.fields.insert(raw_name.to_owned(), value);
            } else {
                let raw_name = source
                    .expressions
                    .get(name)
                    .map_or(name.as_str(), |expression| expression.name.as_str());
                data.unknown_fields
                    .insert(raw_name.to_owned(), BibtexUnknownField { value });
            }
        }

        lit.arxiv_id = lit.arxiv_id.or_else(|| {
            get_field("eprint").and_then(|eprint| {
                get_field("archiveprefix")
                    .is_some_and(|prefix| prefix.trim().eq_ignore_ascii_case("arxiv"))
                    .then(|| clean_arxiv_id(&eprint))
                    .flatten()
            })
        });
        lit.arxiv_id = lit
            .arxiv_id
            .or_else(|| get_field("note").and_then(|note| arxiv_id_from_note(&note)));
        lit.arxiv_id = lit.arxiv_id.or_else(|| {
            lit.doi
                .as_deref()
                .and_then(|doi| strip_prefix_ascii_case_insensitive(doi, "10.48550/arxiv."))
                .and_then(clean_arxiv_id)
        });
        lit.arxiv_id = lit.arxiv_id.or_else(|| {
            let url = lit.url.as_deref()?;
            if !url.to_ascii_lowercase().contains("arxiv.org") {
                return None;
            }
            ARXIV_ID_REGEX
                .find(url)
                .and_then(|matched| clean_arxiv_id(matched.as_str()))
        });
        if lit.arxiv_id.is_some() && entry.entry_type == EntryType::Misc {
            data.legacy_type = Some("preprint".into());
        }
        if entry.entry_type == EntryType::Online {
            data.legacy_type = Some("webpage".into());
        }
        lit.literature_type = data.legacy_projection();

        let mut expressions = BTreeMap::new();
        for (name, raw) in &source.expressions {
            let value_fingerprint = match name.as_str() {
                "author" => authors_fingerprint(&lit.authors),
                "editor" => editors_fingerprint(&data.editors),
                "journal" | "booktitle" => data
                    .source
                    .as_ref()
                    .unwrap()
                    .retained_fields
                    .get(name)
                    .map(|value| fingerprint(value))
                    .unwrap_or_else(|| {
                        fingerprint_value(name, &lit, &data, get_field(name).as_deref())
                    }),
                _ => fingerprint_value(name, &lit, &data, get_field(name).as_deref()),
            };
            expressions.insert(
                name.clone(),
                BibtexExpression {
                    expression: raw.expression.clone(),
                    value_fingerprint,
                    valid: true,
                    dependencies: raw.dependencies.clone(),
                },
            );
        }
        let source_data = data.source.as_mut().expect("source data initialized");
        source_data.expressions = expressions;
        if let Some(author) = source_data.author_identity.as_mut()
            && !source
                .expressions
                .get("author")
                .is_some_and(|expression| expression.dependencies.is_empty())
        {
            author.valid = false;
        }

        report_missing_required_fields(&entry.entry_type, &lit, &data);
        lit.bibtex_data = Some(data);
        Ok(lit)
    }
}

fn legacy_type_for_entry(entry_type: &EntryType) -> LiteratureType {
    match entry_type {
        EntryType::Article => LiteratureType::Article,
        EntryType::Book | EntryType::Booklet | EntryType::InBook | EntryType::InCollection => {
            LiteratureType::Book
        }
        EntryType::InProceedings | EntryType::Proceedings => LiteratureType::Conference,
        EntryType::MastersThesis | EntryType::PhdThesis | EntryType::Thesis => {
            LiteratureType::Thesis
        }
        EntryType::TechReport => LiteratureType::TechnicalReport,
        EntryType::Online => LiteratureType::Webpage,
        _ => LiteratureType::Other,
    }
}

fn parse_year(value: Option<&str>) -> Option<i32> {
    value?.trim().parse().ok()
}

fn parse_entry_date(entry: &Entry) -> Option<(Option<i32>, Option<i32>, Option<i32>)> {
    let PermissiveType::Typed(date) = entry.date().ok()? else {
        return None;
    };
    let date = match date.value {
        DateValue::At(date)
        | DateValue::After(date)
        | DateValue::Before(date)
        | DateValue::Between(date, _) => date,
    };
    Some((
        Some(date.year),
        date.month.map(|month| i32::from(month) + 1),
        date.day.map(|day| i32::from(day) + 1),
    ))
}

fn parse_month(value: Option<&str>) -> Option<i32> {
    let value = value?.trim();
    if let Ok(month) = value.parse::<i32>() {
        return (1..=12).contains(&month).then_some(month);
    }
    let short = value.get(..3).unwrap_or(value).to_ascii_lowercase();
    [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|month| *month == short)
    .map(|index| index as i32 + 1)
}

fn parse_day(value: Option<&str>) -> Option<i32> {
    value?
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|day| (1..=31).contains(day))
}

fn arxiv_id_from_note(note: &str) -> Option<String> {
    let lower = note.to_ascii_lowercase();
    let start = lower.find("arxiv:")? + "arxiv:".len();
    let value = note[start..].trim_start();
    let id = value
        .split(|character: char| character.is_whitespace() || matches!(character, ',' | ';' | ')'))
        .next()?
        .trim();
    clean_arxiv_id(id)
}

fn clean_arxiv_id(value: &str) -> Option<String> {
    let value = value.trim();
    let value = if value
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("arxiv:"))
    {
        value[6..].trim()
    } else {
        value
    };
    text::clean_optional_text(Some(value))
}

fn strip_prefix_ascii_case_insensitive<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .filter(|candidate| candidate.eq_ignore_ascii_case(prefix))
        .map(|_| &value[prefix.len()..])
}

/// Return organization markers only when the saved BibTeX expression still matches the authors.
pub fn institutional_author_flags(literature: &Literature) -> Option<Vec<bool>> {
    let identity = literature
        .bibtex_data
        .as_ref()?
        .source
        .as_ref()?
        .author_identity
        .as_ref()?;
    if !identity.valid || identity.authors_fingerprint != authors_fingerprint(&literature.authors) {
        return None;
    }
    let names = split_names_expression(&identity.expression)?;
    if names.len() != literature.authors.len() {
        return None;
    }
    Some(
        names
            .into_iter()
            .map(|name| strip_complete_group(name).is_some())
            .collect(),
    )
}

fn parse_editors(
    source: &safety::EntrySource,
    people: &[biblatex::Person],
    semantic_value: Option<&str>,
    key: &str,
) -> Vec<BibtexEditor> {
    let Some(raw) = source.expressions.get("editor") else {
        return semantic_value
            .map(|source| {
                vec![BibtexEditor::Unresolved {
                    source: source.to_owned(),
                }]
            })
            .unwrap_or_default();
    };
    if !raw.dependencies.is_empty() {
        return vec![BibtexEditor::Unresolved {
            source: semantic_value.unwrap_or(&raw.expression).to_owned(),
        }];
    }
    let Some(parts) = split_names_expression(&raw.expression) else {
        warn!(
            "BibTeX entry '{}' editor field retained as unresolved source text",
            key
        );
        return vec![BibtexEditor::Unresolved {
            source: raw.expression.clone(),
        }];
    };
    if parts.len() != people.len() {
        warn!(
            "BibTeX entry '{}' editor names could not be matched safely",
            key
        );
        return vec![BibtexEditor::Unresolved {
            source: raw.expression.clone(),
        }];
    }
    parts
        .into_iter()
        .zip(people)
        .map(|(part, person)| {
            if strip_complete_group(part).is_some() {
                return BibtexEditor::Organization {
                    name: person.name.clone(),
                    source: Some(part.trim().to_owned()),
                };
            }
            let mut given = person.given_name.split_whitespace();
            let first = given.next().unwrap_or_default().to_owned();
            let middle = given.collect::<Vec<_>>().join(" ");
            BibtexEditor::Person {
                family: person.name.clone(),
                given: (!first.is_empty()).then_some(first),
                middle: (!middle.is_empty()).then_some(middle),
                prefix: text::clean_optional_text(Some(&person.prefix)),
                suffix: text::clean_optional_text(Some(&person.suffix)),
                source: Some(part.trim().to_owned()),
            }
        })
        .collect()
}

fn split_names_expression(expression: &str) -> Option<Vec<&str>> {
    let expression = strip_field_delimiter(expression)?;
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut escaped = false;
    let mut start = 0usize;
    let bytes = expression.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let character = expression[index..].chars().next()?;
        if escaped {
            escaped = false;
            index += character.len_utf8();
            continue;
        }
        match character {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => depth = depth.checked_sub(1)?,
            'a' | 'A' if depth == 0 && index > start && bytes[index - 1].is_ascii_whitespace() => {
                let after_word = index.checked_add(3)?;
                if expression
                    .get(index..after_word)
                    .is_some_and(|word| word.eq_ignore_ascii_case("and"))
                    && bytes.get(after_word).is_some_and(u8::is_ascii_whitespace)
                {
                    result.push(expression[start..index - 1].trim());
                    index = after_word + 1;
                    while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
                        index += 1;
                    }
                    start = index;
                    continue;
                }
            }
            _ => {}
        }
        index += character.len_utf8();
    }
    if depth != 0 {
        return None;
    }
    result.push(expression[start..].trim());
    (!result.iter().any(|part| part.is_empty())).then_some(result)
}

fn strip_field_delimiter(value: &str) -> Option<&str> {
    let value = value.trim();
    if value.len() >= 2
        && ((value.starts_with('{')
            && value.ends_with('}')
            && strip_complete_group(value).is_some())
            || (value.starts_with('"') && value.ends_with('"')))
    {
        Some(&value[1..value.len() - 1])
    } else {
        None
    }
}

fn strip_complete_group(value: &str) -> Option<&str> {
    let value = value.trim();
    if !value.starts_with('{') || !value.ends_with('}') {
        return None;
    }
    let mut depth = 0usize;
    let mut escaped = false;
    for (index, character) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 && index + character.len_utf8() != value.len() {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0).then_some(&value[1..value.len() - 1])
}

fn fingerprint_value(name: &str, lit: &Literature, data: &BibtexData, raw: Option<&str>) -> String {
    let value = match name {
        "title" => Some(lit.title.clone()),
        "year" => lit.year.map(|value| value.to_string()),
        "month" => lit.month.and_then(month_name).map(str::to_owned),
        "day" => lit.day.map(|value| value.to_string()),
        "volume" => lit.volume.clone(),
        "number" | "issue" => lit.issue.clone(),
        "pages" => lit.pages.clone(),
        "journal" | "booktitle" => lit
            .publication
            .as_ref()
            .map(|publication| publication.name.clone()),
        "doi" => lit.doi.clone(),
        "url" => lit.url.clone(),
        "abstract" => lit.abstract_text.clone(),
        _ => data
            .fields
            .iter()
            .find(|(field, _)| field.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
            .or_else(|| {
                data.unknown_fields
                    .iter()
                    .find(|(field, _)| field.eq_ignore_ascii_case(name))
                    .map(|(_, field)| field.value.clone())
            }),
    };
    fingerprint(value.as_deref().or(raw).unwrap_or_default())
}

fn report_missing_required_fields(entry_type: &EntryType, lit: &Literature, data: &BibtexData) {
    let has = |field: &str| {
        data.fields
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(field))
            .is_some_and(|(_, value)| !value.trim().is_empty())
    };
    let mut missing = Vec::new();
    let mut require = |present: bool, name: &'static str| {
        if !present {
            missing.push(name);
        }
    };
    match entry_type {
        EntryType::Article => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.is_empty(), "title");
            require(lit.publication.is_some(), "journal");
            require(lit.year.is_some(), "year");
        }
        EntryType::Book => {
            require(
                !lit.authors.is_empty() || !data.editors.is_empty(),
                "author or editor",
            );
            require(!lit.title.is_empty(), "title");
            require(has("publisher"), "publisher");
            require(lit.year.is_some(), "year");
        }
        EntryType::Booklet => require(!lit.title.is_empty(), "title"),
        EntryType::InBook => {
            require(
                !lit.authors.is_empty() || !data.editors.is_empty(),
                "author or editor",
            );
            require(!lit.title.is_empty(), "title");
            require(lit.pages.is_some() || has("chapter"), "chapter or pages");
            require(has("publisher"), "publisher");
            require(lit.year.is_some(), "year");
        }
        EntryType::InCollection => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.is_empty(), "title");
            require(lit.publication.is_some(), "booktitle");
            require(has("publisher"), "publisher");
            require(lit.year.is_some(), "year");
        }
        EntryType::InProceedings => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.is_empty(), "title");
            require(lit.publication.is_some(), "booktitle");
            require(lit.year.is_some(), "year");
        }
        EntryType::Manual => require(!lit.title.is_empty(), "title"),
        EntryType::MastersThesis | EntryType::PhdThesis => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.is_empty(), "title");
            require(has("school"), "school");
            require(lit.year.is_some(), "year");
        }
        EntryType::Proceedings => {
            require(!lit.title.is_empty(), "title");
            require(lit.year.is_some(), "year");
        }
        EntryType::TechReport => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.is_empty(), "title");
            require(has("institution"), "institution");
            require(lit.year.is_some(), "year");
        }
        EntryType::Unpublished => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.is_empty(), "title");
            require(has("note"), "note");
        }
        EntryType::Misc => {}
        _ => {}
    }
    if !missing.is_empty() {
        warn!(
            "BibTeX entry '{}' is missing required field(s): {}",
            data.source
                .as_ref()
                .and_then(|source| source.citation_key.as_deref())
                .unwrap_or("unknown"),
            missing.join(", ")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{BibTeXExporter, Exporter};

    fn parse_one(input: &str) -> Literature {
        let mut items = BibTeXParser::parse(input).expect("BibTeX should parse");
        assert_eq!(items.len(), 1);
        items.remove(0)
    }

    #[test]
    fn incomplete_field_delimiters_are_rejected() {
        assert_eq!(strip_field_delimiter("\""), None);
        assert_eq!(strip_field_delimiter("{"), None);
        assert_eq!(strip_field_delimiter("\"quoted\""), Some("quoted"));
        assert_eq!(strip_field_delimiter("{braced}"), Some("braced"));
    }

    #[test]
    fn conference_alias_is_exported_as_inproceedings() {
        let item = parse_one(
            r#"@conference{paper, title={Paper}, author={Doe, Jane}, booktitle={Proceedings of the Test Conference}, year={2025}}"#,
        );
        assert_eq!(item.literature_type, LiteratureType::Conference);
        let output = BibTeXExporter.export_to_string(&[item], false).unwrap();
        assert!(output.contains("@inproceedings{"), "{output}");
        let roundtrip = parse_one(&output);
        assert_eq!(
            roundtrip.bibtex_data.unwrap().entry_type.as_deref(),
            Some("inproceedings")
        );
    }

    #[test]
    fn imports_classic_entry_types_without_collapsing_distinctions() {
        let input = r#"
            @article{article, title={An Article}, journal={Journal}, year=2024}
            @book{book, title={A Book}, publisher={Press}, year=2024}
            @booklet{booklet, title={A Booklet}}
            @inbook{inbook, title={A Book}, chapter={3}, publisher={Press}, year=2024}
            @incollection{incollection, title={A Chapter}, booktitle={A Collection}, publisher={Press}, year=2024}
            @inproceedings{paper, title={A Paper}, booktitle={Proceedings of the 42nd Conference}, year=2024}
            @manual{manual, title={A Manual}}
            @mastersthesis{masters, title={A Masters Thesis}, school={University}, year=2024}
            @phdthesis{phd, title={A Doctoral Thesis}, school={University}, year=2024}
            @misc{misc, title={A Miscellaneous Work}}
            @proceedings{proceedings, title={Proceedings Volume}, year=2024}
            @techreport{report, title={A Report}, institution={Institute}, year=2024}
            @unpublished{unpublished, title={A Manuscript}, note={Unpublished}}
        "#;
        let items = BibTeXParser::parse(input).expect("all classic types should parse");
        let data = items
            .iter()
            .map(|item| {
                let data = item.bibtex_data.as_ref().unwrap();
                (
                    data.source
                        .as_ref()
                        .unwrap()
                        .citation_key
                        .as_deref()
                        .unwrap(),
                    data.entry_type.as_deref().unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        for (key, entry_type) in [
            ("article", "article"),
            ("book", "book"),
            ("booklet", "booklet"),
            ("inbook", "inbook"),
            ("incollection", "incollection"),
            ("paper", "inproceedings"),
            ("manual", "manual"),
            ("masters", "mastersthesis"),
            ("phd", "phdthesis"),
            ("misc", "misc"),
            ("proceedings", "proceedings"),
            ("report", "techreport"),
            ("unpublished", "unpublished"),
        ] {
            assert_eq!(data[key], entry_type, "entry {key}");
        }
        let by_key = items
            .iter()
            .map(|item| {
                (
                    item.bibtex_data
                        .as_ref()
                        .unwrap()
                        .source
                        .as_ref()
                        .unwrap()
                        .citation_key
                        .as_deref()
                        .unwrap(),
                    item,
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert!(
            by_key["paper"]
                .publication
                .as_ref()
                .is_some_and(
                    |publication| publication.publication_type == PublicationType::Conference
                )
        );
        assert_eq!(
            by_key["paper"]
                .bibtex_data
                .as_ref()
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .original_booktitle
                .as_deref(),
            Some("Proceedings of the 42nd Conference")
        );
        assert!(
            by_key["incollection"]
                .publication
                .as_ref()
                .is_some_and(|publication| publication.publication_type == PublicationType::Book)
        );
        assert!(by_key["inbook"].publication.is_none());
        assert!(by_key["proceedings"].publication.is_none());
    }

    #[test]
    fn retains_mismatched_publication_fields_and_unknown_entry_fields() {
        let item = parse_one(
            r#"@myCustomType{key, title={A Title}, journal={Journal Source}, booktitle={Book Source}, x-Note={Keep Me}}"#,
        );
        assert_eq!(item.literature_type, LiteratureType::Other);
        assert!(item.publication.is_none());
        let data = item.bibtex_data.as_ref().unwrap();
        assert_eq!(data.entry_type.as_deref(), Some("myCustomType"));
        assert_eq!(
            data.source.as_ref().unwrap().retained_fields["journal"],
            "Journal Source"
        );
        assert_eq!(
            data.source.as_ref().unwrap().retained_fields["booktitle"],
            "Book Source"
        );
        assert_eq!(data.unknown_fields["x-Note"].value, "Keep Me");

        let exported = BibTeXExporter
            .export_to_string(&[item], false)
            .expect("unknown type should export");
        assert!(exported.starts_with("@myCustomType{"));
        assert!(exported.contains("journal = {Journal Source}"));
        assert!(exported.contains("booktitle = {Book Source}"));
        assert!(exported.contains("x-Note = {Keep Me}"));
    }

    #[test]
    fn recognizes_case_insensitive_macros_and_parenthesized_entries() {
        let item = parse_one(
            r#"@string{JOURNALNAME = {Journal of Tests}}
               @article(test, title={A Title}, journal=journalname, month=aug, year=2024)"#,
        );
        assert_eq!(item.publication.as_ref().unwrap().name, "Journal of Tests");
        assert_eq!(item.month, Some(8));
        let expression = &item
            .bibtex_data
            .as_ref()
            .unwrap()
            .source
            .as_ref()
            .unwrap()
            .expressions["journal"];
        assert_eq!(expression.dependencies, ["journalname"]);
        let exported = BibTeXExporter.export_to_string(&[item], false).unwrap();
        assert!(exported.contains("macro expressions flattened"));
        assert!(exported.contains("journal = {Journal of Tests}"));
        assert!(!exported.contains("journal = journalname"));
    }

    #[test]
    fn resolves_crossref_and_xdata_values_before_flat_export() {
        let input = r#"
            @proceedings{parent, title={Proceedings of the Test Conference}, year=2024, publisher={Press}}
            @inproceedings{child, title={A Paper}, author={Smith, Jane}, crossref={parent}}
            @xdata{shared, publisher={XData Press}, year=2023}
            @book{xdata-child, title={A Book}, xdata={shared}}
        "#;
        let items = BibTeXParser::parse(input).expect("references should resolve");
        let child = items
            .iter()
            .find(|item| {
                item.bibtex_data
                    .as_ref()
                    .unwrap()
                    .source
                    .as_ref()
                    .unwrap()
                    .citation_key
                    .as_deref()
                    == Some("child")
            })
            .unwrap();
        assert_eq!(child.year, Some(2024));
        assert_eq!(child.publication.as_ref().unwrap().name, "Test Conference");
        assert!(
            child
                .bibtex_data
                .as_ref()
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .references
                .contains_key("crossref")
        );
        let exported = BibTeXExporter
            .export_to_string(std::slice::from_ref(child), false)
            .unwrap();
        assert!(exported.contains("booktitle = {Proceedings of the Test Conference}"));
        assert!(!exported.contains("crossref ="));

        let xdata_child = items
            .iter()
            .find(|item| {
                item.bibtex_data
                    .as_ref()
                    .unwrap()
                    .source
                    .as_ref()
                    .unwrap()
                    .citation_key
                    .as_deref()
                    == Some("xdata-child")
            })
            .unwrap();
        assert_eq!(xdata_child.year, Some(2023));
        assert_eq!(
            xdata_child.bibtex_data.as_ref().unwrap().fields["publisher"],
            "XData Press"
        );
        assert!(
            xdata_child
                .bibtex_data
                .as_ref()
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .references
                .contains_key("xdata")
        );
    }

    #[test]
    fn keeps_doi_and_url_while_extracting_arxiv_identifier() {
        let item = parse_one(
            r#"@article{arxiv, title={An Article}, doi={10.48550/ARXIV.2401.01234v2}, url={https://arxiv.org/abs/2401.01234v2}}"#,
        );
        assert_eq!(item.doi.as_deref(), Some("10.48550/ARXIV.2401.01234v2"));
        assert_eq!(
            item.url.as_deref(),
            Some("https://arxiv.org/abs/2401.01234v2")
        );
        assert_eq!(item.arxiv_id.as_deref(), Some("2401.01234v2"));
    }

    #[test]
    fn preserves_editor_order_and_organization_identity() {
        let item = parse_one(
            r#"@book{editors, title={Edited Work}, editor={{Research and Development} and Smith, John Paul}}"#,
        );
        let editors = &item.bibtex_data.as_ref().unwrap().editors;
        assert_eq!(editors.len(), 2);
        assert!(
            matches!(&editors[0], BibtexEditor::Organization { name, .. } if name == "Research and Development")
        );
        assert!(
            matches!(&editors[1], BibtexEditor::Person { family, given: Some(given), middle: Some(middle), .. } if family == "Smith" && given == "John" && middle == "Paul")
        );
    }

    #[test]
    fn institutional_author_markers_follow_the_saved_author_sequence() {
        let mut item =
            parse_one(r#"@article{k,title={Paper},author={{Test Society} and Doe, Jane}}"#);
        assert_eq!(institutional_author_flags(&item), Some(vec![true, false]));
        item.authors.swap(0, 1);
        assert_eq!(institutional_author_flags(&item), None);
    }

    #[test]
    fn keeps_month_day_publisher_and_extensions_for_export() {
        let item = parse_one(
            r#"@book{fields, title={A Book}, publisher={Press}, year=2024, month=aug, day=12, address={London}, isbn={123}}"#,
        );
        assert_eq!(item.year, Some(2024));
        assert_eq!(item.month, Some(8));
        assert_eq!(item.day, Some(12));
        let exported = BibTeXExporter.export_to_string(&[item], false).unwrap();
        assert!(exported.contains("publisher = {Press}"));
        assert!(exported.contains("month = aug"));
        assert!(exported.contains("day = 12"));
        assert!(exported.contains("address = {London}"));
        assert!(exported.contains("isbn = {123}"));
    }

    #[test]
    fn misc_arxiv_identifier_is_merged_into_note_without_moving_year() {
        let item = parse_one(
            r#"@misc{preprint, title={A Preprint}, year=2021, note={Technical report}, eprint={2012.08565}, archiveprefix={arXiv}}"#,
        );
        assert_eq!(item.year, Some(2021));
        assert_eq!(item.arxiv_id.as_deref(), Some("2012.08565"));
        let exported = BibTeXExporter.export_to_string(&[item], false).unwrap();
        assert!(exported.contains("year = 2021"));
        assert!(exported.contains("note = {Technical report; arXiv: 2012.08565}"));
        assert!(!exported.contains("eprint ="));
        assert!(!exported.contains("archiveprefix ="));
    }

    #[test]
    fn preserves_conference_identity_but_exports_stable_name_once() {
        let item = parse_one(
            r#"@inproceedings{paper, title={A Paper}, booktitle={Proceedings of the Thirty-Fourth International Joint Conference on Artificial Intelligence, IJCAI-25}, year=2025}"#,
        );
        let stable_name = item.publication.as_ref().unwrap().name.clone();
        assert_eq!(
            item.bibtex_data
                .as_ref()
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .original_booktitle
                .as_deref(),
            Some(
                "Proceedings of the Thirty-Fourth International Joint Conference on Artificial Intelligence, IJCAI-25"
            )
        );
        let exported = BibTeXExporter.export_to_string(&[item], false).unwrap();
        let expected = format!("booktitle = {{Proceedings of the {stable_name}}}");
        assert!(exported.contains(&expected));
        assert_eq!(exported.matches("booktitle =").count(), 1);
    }
}
