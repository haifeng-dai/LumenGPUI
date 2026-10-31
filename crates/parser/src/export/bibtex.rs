use super::{Exporter, conference_display_name, publication_display_name};
use crate::bibtex::{authors_fingerprint, editors_fingerprint, month_name, preserved_expression};
use anyhow::{Result, anyhow, bail};
use models::{BibtexData, BibtexEditor, Literature, LiteratureType, PublicationType};
use regex::Regex;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::sync::LazyLock;

static RE_HYPHEN_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-+").unwrap());

pub struct BibTeXExporter;

impl BibTeXExporter {
    fn lit_to_bib(&self, lit: &Literature, key: &str, abbreviate_journal: bool) -> Result<String> {
        let data = lit.bibtex_data.as_ref();
        if let Some(data) = data {
            data.validate()
                .map_err(|error| anyhow!("Invalid BibTeX data for '{}': {error}", lit.title))?;
        }
        let entry_type = entry_type(lit, data)?;
        let allowed = allowed_fields(&entry_type.to_ascii_lowercase());
        let mut output = format!("@{entry_type}{{{key},\n");
        for field in missing_required_fields(lit, data, &entry_type) {
            writeln!(output, "% WARNING: missing required BibTeX field: {field}")?;
        }
        if let Some(source) = data.and_then(|data| data.source.as_ref()) {
            let flattened = source
                .expressions
                .iter()
                .filter(|(_, expression)| expression.valid && !expression.dependencies.is_empty())
                .map(|(field, _)| field.as_str())
                .collect::<Vec<_>>();
            if !flattened.is_empty() {
                writeln!(
                    output,
                    "% NOTE: macro expressions flattened to resolved values: {}",
                    flattened.join(", ")
                )?;
            }
            if !source.references.is_empty() {
                writeln!(
                    output,
                    "% NOTE: crossref/xdata links were removed; resolved inherited values are written inline when available"
                )?;
            }
        }

        let mut written = HashSet::new();
        write_field(&mut output, &mut written, data, "title", Some(&lit.title))?;
        write_field(
            &mut output,
            &mut written,
            data,
            "abstract",
            lit.abstract_text.as_deref(),
        )?;

        if allowed.contains(&"author") {
            let author_value = authors_value(lit);
            let raw_author = data
                .and_then(|data| data.source.as_ref())
                .and_then(|source| source.author_identity.as_ref())
                .filter(|identity| {
                    identity.valid
                        && identity.authors_fingerprint == authors_fingerprint(&lit.authors)
                })
                .map(|identity| identity.expression.as_str());
            write_field_with_raw(
                &mut output,
                &mut written,
                "author",
                &author_value,
                raw_author,
            )?;
        }

        if allowed.contains(&"editor") {
            let value = editors_value(data.map(|data| data.editors.as_slice()).unwrap_or_default());
            let raw_editor = data.and_then(|data| {
                let expression = data
                    .source
                    .as_ref()?
                    .expressions
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("editor"))?
                    .1;
                (expression.valid
                    && expression.dependencies.is_empty()
                    && expression.value_fingerprint == editors_fingerprint(&data.editors))
                .then_some(expression.expression.as_str())
            });
            write_field_with_raw(&mut output, &mut written, "editor", &value, raw_editor)?;
        }

        if entry_type == "article"
            && let Some(publication) = lit.publication.as_ref()
            && publication.publication_type == PublicationType::Journal
        {
            let name = publication_display_name(publication, abbreviate_journal);
            write_field(&mut output, &mut written, data, "journal", Some(&name))?;
        } else if entry_type == "inproceedings"
            && let Some(publication) = lit.publication.as_ref()
            && publication.publication_type == PublicationType::Conference
        {
            let name = conference_display_name(&publication.name);
            write_field_with_source_value(
                &mut output,
                &mut written,
                data,
                "booktitle",
                Some(&name),
                None,
            )?;
        } else if entry_type == "incollection"
            && let Some(publication) = lit.publication.as_ref()
            && publication.publication_type == PublicationType::Book
        {
            let name = publication_display_name(publication, false);
            write_field_with_source_value(
                &mut output,
                &mut written,
                data,
                "booktitle",
                Some(&name),
                None,
            )?;
        }

        if allowed.contains(&"year")
            && let Some(year) = lit.year
        {
            let value = year.to_string();
            write_field(&mut output, &mut written, data, "year", Some(&value))?;
        }
        if allowed.contains(&"month")
            && let Some(month) = lit.month.and_then(month_name)
        {
            write_field(&mut output, &mut written, data, "month", Some(month))?;
        }
        if allowed.contains(&"day")
            && let Some(day) = lit.day
        {
            let value = day.to_string();
            write_field(&mut output, &mut written, data, "day", Some(&value))?;
        }
        if allowed.contains(&"volume") {
            write_field(
                &mut output,
                &mut written,
                data,
                "volume",
                lit.volume.as_deref(),
            )?;
        }
        if allowed.contains(&"number") {
            write_field(
                &mut output,
                &mut written,
                data,
                "number",
                lit.issue.as_deref(),
            )?;
        }
        if allowed.contains(&"pages")
            && let Some(pages) = lit.pages.as_deref()
        {
            let pages = RE_HYPHEN_RUN
                .replace_all(pages, |captures: &regex::Captures| {
                    if captures[0].len() == 1 {
                        "--".to_owned()
                    } else {
                        captures[0].to_owned()
                    }
                })
                .into_owned();
            write_field_with_source_value(
                &mut output,
                &mut written,
                data,
                "pages",
                Some(&pages),
                lit.pages.as_deref(),
            )?;
        }

        for field in allowed {
            let note;
            let value = if *field == "note" {
                note = note_value(data, lit.arxiv_id.as_deref(), entry_type == "misc");
                note.as_deref()
            } else {
                field_value(lit, data, field)
            };
            write_field(&mut output, &mut written, data, field, value)?;
        }

        if let Some(data) = data {
            if let Some(source) = data.source.as_ref() {
                for (name, value) in &source.retained_fields {
                    write_field_with_source_value(
                        &mut output,
                        &mut written,
                        Some(data),
                        name,
                        Some(value),
                        Some(value),
                    )?;
                }
            }

            for (name, value) in &data.fields {
                let lower = name.to_ascii_lowercase();
                let is_extension = matches!(
                    lower.as_str(),
                    "archiveprefix"
                        | "eprint"
                        | "isbn"
                        | "issn"
                        | "keywords"
                        | "language"
                        | "location"
                        | "primaryclass"
                        | "urldate"
                ) || !is_classic_type(&entry_type);
                let arxiv_moved_to_note = entry_type.eq_ignore_ascii_case("misc")
                    && lit.arxiv_id.is_some()
                    && matches!(lower.as_str(), "archiveprefix" | "eprint");
                if (allowed.iter().any(|field| field.eq_ignore_ascii_case(name)) || is_extension)
                    && !arxiv_moved_to_note
                {
                    write_field(&mut output, &mut written, Some(data), name, Some(value))?;
                }
            }
        }
        if let Some(data) = data {
            for (name, value) in &data.unknown_fields {
                if !written.contains(&name.to_ascii_lowercase()) {
                    write_field(
                        &mut output,
                        &mut written,
                        Some(data),
                        name,
                        Some(&value.value),
                    )?;
                }
            }
        }

        output.push_str("}\n");
        Ok(output)
    }
}

impl Exporter for BibTeXExporter {
    fn format_name(&self) -> &'static str {
        "BibTeX"
    }

    fn export_to_string(&self, items: &[Literature], abbreviate_journal: bool) -> Result<String> {
        let keys = citation_keys(items)?;
        let entries = items
            .iter()
            .zip(keys)
            .map(|(item, key)| self.lit_to_bib(item, &key, abbreviate_journal))
            .collect::<Result<Vec<_>>>()?;
        Ok(entries.join("\n"))
    }
}

fn entry_type(lit: &Literature, data: Option<&BibtexData>) -> Result<String> {
    // A linked publication determines the business category. Preserve a more
    // specific source entry only when it describes the same category.
    let source_type = data.and_then(|data| data.entry_type.as_deref());
    let publication_type = lit.publication.as_ref().map(|publication| {
        let source = source_type.unwrap_or_default().to_ascii_lowercase();
        match publication.publication_type {
            PublicationType::Journal => "article",
            PublicationType::Conference => match source.as_str() {
                "proceedings" => "proceedings",
                _ => "inproceedings",
            },
            PublicationType::Book => match source.as_str() {
                "inbook" => "inbook",
                "incollection" => "incollection",
                "booklet" => "booklet",
                _ => "book",
            },
        }
    });
    let entry_type = publication_type
        .or(source_type)
        .unwrap_or(match &lit.literature_type {
            LiteratureType::Article => "article",
            LiteratureType::Book => "book",
            LiteratureType::Conference => "inproceedings",
            LiteratureType::TechnicalReport => "techreport",
            LiteratureType::Preprint | LiteratureType::Webpage | LiteratureType::Other => "misc",
            LiteratureType::Thesis => "misc",
        });
    let entry_type = if entry_type.eq_ignore_ascii_case("conference") {
        "inproceedings".to_owned()
    } else {
        entry_type.to_owned()
    };
    if !valid_identifier(&entry_type) {
        bail!("Invalid BibTeX entry type: {entry_type:?}");
    }
    let lower = entry_type.to_ascii_lowercase();
    Ok(if is_classic_type(&entry_type) {
        lower
    } else {
        entry_type
    })
}

fn is_classic_type(entry_type: &str) -> bool {
    matches!(
        entry_type.to_ascii_lowercase().as_str(),
        "article"
            | "book"
            | "booklet"
            | "inbook"
            | "incollection"
            | "inproceedings"
            | "manual"
            | "mastersthesis"
            | "misc"
            | "phdthesis"
            | "proceedings"
            | "techreport"
            | "unpublished"
    )
}

fn allowed_fields(entry_type: &str) -> &'static [&'static str] {
    match entry_type {
        "article" => &[
            "abstract", "annote", "author", "day", "doi", "key", "month", "note", "number",
            "pages", "title", "url", "volume", "year",
        ],
        "book" => &[
            "address",
            "annote",
            "author",
            "day",
            "doi",
            "edition",
            "editor",
            "key",
            "month",
            "note",
            "number",
            "publisher",
            "series",
            "title",
            "url",
            "volume",
            "year",
        ],
        "booklet" => &[
            "address",
            "annote",
            "author",
            "day",
            "doi",
            "howpublished",
            "key",
            "month",
            "note",
            "title",
            "url",
            "year",
        ],
        "inbook" => &[
            "address",
            "annote",
            "author",
            "chapter",
            "day",
            "doi",
            "edition",
            "editor",
            "key",
            "month",
            "note",
            "number",
            "pages",
            "publisher",
            "series",
            "title",
            "type",
            "url",
            "volume",
            "year",
        ],
        "incollection" => &[
            "address",
            "annote",
            "author",
            "chapter",
            "day",
            "doi",
            "edition",
            "editor",
            "key",
            "month",
            "note",
            "number",
            "pages",
            "publisher",
            "series",
            "title",
            "type",
            "url",
            "volume",
            "year",
        ],
        "inproceedings" => &[
            "abstract",
            "address",
            "annote",
            "author",
            "day",
            "doi",
            "editor",
            "key",
            "month",
            "note",
            "number",
            "organization",
            "pages",
            "publisher",
            "series",
            "title",
            "url",
            "volume",
            "year",
        ],
        "manual" => &[
            "abstract",
            "address",
            "annote",
            "author",
            "day",
            "doi",
            "edition",
            "key",
            "month",
            "note",
            "organization",
            "title",
            "url",
            "year",
        ],
        "mastersthesis" | "phdthesis" => &[
            "address", "annote", "author", "day", "doi", "key", "month", "note", "school", "title",
            "type", "url", "year",
        ],
        "proceedings" => &[
            "abstract",
            "address",
            "annote",
            "day",
            "doi",
            "editor",
            "key",
            "month",
            "note",
            "number",
            "organization",
            "publisher",
            "series",
            "title",
            "url",
            "volume",
            "year",
        ],
        "techreport" => &[
            "address",
            "annote",
            "author",
            "day",
            "doi",
            "institution",
            "key",
            "month",
            "note",
            "number",
            "title",
            "type",
            "url",
            "year",
        ],
        "unpublished" => &[
            "annote", "author", "day", "doi", "key", "month", "note", "title", "url", "year",
        ],
        _ => &[
            "abstract",
            "annote",
            "author",
            "day",
            "doi",
            "editor",
            "howpublished",
            "key",
            "month",
            "note",
            "title",
            "url",
            "year",
        ],
    }
}

fn field_value<'a>(
    lit: &'a Literature,
    data: Option<&'a BibtexData>,
    field: &str,
) -> Option<&'a str> {
    match field {
        "abstract" => lit.abstract_text.as_deref(),
        "doi" => lit.doi.as_deref(),
        "url" => lit.url.as_deref(),
        _ if field == "publisher" => data
            .and_then(|data| find_field(&data.fields, field).map(String::as_str))
            .or_else(|| {
                lit.publication
                    .as_ref()
                    .and_then(|publication| publication.publisher.as_deref())
            }),
        _ => data.and_then(|data| find_field(&data.fields, field).map(String::as_str)),
    }
}

fn find_field<'a>(fields: &'a BTreeMap<String, String>, name: &str) -> Option<&'a String> {
    fields
        .iter()
        .find(|(field, value)| field.eq_ignore_ascii_case(name) && !value.trim().is_empty())
        .map(|(_, value)| value)
}

fn note_value(
    data: Option<&BibtexData>,
    arxiv_id: Option<&str>,
    include_arxiv: bool,
) -> Option<String> {
    let note = data
        .and_then(|data| find_field(&data.fields, "note"))
        .map(String::as_str);
    let arxiv_id = include_arxiv
        .then_some(arxiv_id)
        .flatten()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    match (note, arxiv_id) {
        (Some(note), Some(id)) if !note_has_arxiv_id(note, id) => {
            Some(format!("{note}; arXiv: {id}"))
        }
        (Some(note), _) => Some(note.to_owned()),
        (None, Some(id)) => Some(format!("arXiv: {id}")),
        (None, None) => None,
    }
}

fn note_has_arxiv_id(note: &str, id: &str) -> bool {
    let note = note.to_ascii_lowercase();
    let id = id.to_ascii_lowercase();
    note.match_indices("arxiv:")
        .any(|(index, _)| note[index + "arxiv:".len()..].trim_start().starts_with(&id))
}

fn authors_value(lit: &Literature) -> String {
    lit.authors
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
                author.first_name.trim(),
                author.middle_name.as_deref().unwrap_or_default().trim(),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
            match (author.last_name.trim().is_empty(), given.is_empty()) {
                (true, true) => String::new(),
                (true, false) => given,
                (false, true) => author.last_name.trim().to_owned(),
                (false, false) => format!("{}, {given}", author.last_name.trim()),
            }
        })
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(" and ")
}

fn editors_value(editors: &[BibtexEditor]) -> String {
    editors
        .iter()
        .map(|editor| match editor {
            BibtexEditor::Person {
                family,
                given,
                middle,
                prefix,
                suffix,
                ..
            } => {
                let given = [
                    given.as_deref().unwrap_or_default(),
                    middle.as_deref().unwrap_or_default(),
                ]
                .into_iter()
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
                let family = [
                    prefix.as_deref().unwrap_or_default(),
                    family,
                    suffix.as_deref().unwrap_or_default(),
                ]
                .into_iter()
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
                if given.is_empty() {
                    family
                } else {
                    format!("{family}, {given}")
                }
            }
            BibtexEditor::Organization { name, .. } => format!("{{{name}}}"),
            BibtexEditor::Unresolved { source } => source.clone(),
        })
        .filter(|name| !name.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" and ")
}

fn write_field(
    output: &mut String,
    written: &mut HashSet<String>,
    data: Option<&BibtexData>,
    field: &str,
    value: Option<&str>,
) -> Result<()> {
    write_field_with_source_value(output, written, data, field, value, value)
}

fn write_field_with_source_value(
    output: &mut String,
    written: &mut HashSet<String>,
    data: Option<&BibtexData>,
    field: &str,
    value: Option<&str>,
    source_value: Option<&str>,
) -> Result<()> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    let raw = source_value.and_then(|source_value| preserved_expression(data, field, source_value));
    write_field_with_raw(output, written, field, value, raw)
}

fn write_field_with_raw(
    output: &mut String,
    written: &mut HashSet<String>,
    field: &str,
    value: &str,
    raw: Option<&str>,
) -> Result<()> {
    if value.trim().is_empty() {
        return Ok(());
    }
    if !valid_identifier(field) {
        bail!("Invalid BibTeX field name: {field:?}");
    }
    let name = field.to_ascii_lowercase();
    if !written.insert(name) {
        return Ok(());
    }
    if let Some(raw) = raw.filter(|raw| crate::bibtex::safe_value_expression(raw)) {
        writeln!(output, "  {field} = {raw},")?;
    } else {
        writeln!(output, "  {field} = {{{}}},", escape_value(value))?;
    }
    Ok(())
}

fn valid_identifier(value: &str) -> bool {
    value.chars().next().is_some_and(|character| {
        !matches!(character, ':' | '<' | '-' | '>') && bibtex_identifier_character(character)
    }) && value.chars().all(bibtex_identifier_character)
}

fn bibtex_identifier_character(character: char) -> bool {
    !matches!(
        character,
        '@' | '{' | '}' | '"' | '#' | '\'' | '(' | ')' | ',' | '=' | '%' | '\\' | '~'
    ) && !character.is_control()
        && !character.is_whitespace()
}

fn escape_value(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    let mut unmatched_braces = HashSet::new();
    let mut opening_braces = Vec::new();
    let mut skip_next = false;
    for (index, character) in value.char_indices() {
        if skip_next {
            skip_next = false;
            continue;
        }
        match character {
            '\\' => skip_next = true,
            '{' => opening_braces.push(index),
            '}' => {
                if opening_braces.pop().is_none() {
                    unmatched_braces.insert(index);
                }
            }
            _ => {}
        }
    }
    unmatched_braces.extend(opening_braces);
    let mut trailing_backslashes = 0usize;
    for (index, character) in value.char_indices() {
        if unmatched_braces.contains(&index) {
            escaped.push('\\');
        }
        match character {
            '\n' | '\r' => {
                escaped.push(' ');
                trailing_backslashes = 0;
            }
            '\\' => {
                escaped.push('\\');
                trailing_backslashes += 1;
            }
            _ => {
                if matches!(character, '%' | '&' | '#' | '_' | '$') && trailing_backslashes % 2 == 0
                {
                    escaped.push('\\');
                }
                escaped.push(character);
                trailing_backslashes = 0;
            }
        }
    }
    escaped
}

fn missing_required_fields(
    lit: &Literature,
    data: Option<&BibtexData>,
    entry_type: &str,
) -> Vec<&'static str> {
    let has = |name: &str| {
        data.and_then(|data| find_field(&data.fields, name))
            .is_some_and(|value| !value.trim().is_empty())
    };
    let has_publisher = has("publisher")
        || lit
            .publication
            .as_ref()
            .and_then(|publication| publication.publisher.as_deref())
            .is_some_and(|value| !value.trim().is_empty());
    let mut missing = Vec::new();
    let mut require = |present: bool, name| {
        if !present {
            missing.push(name);
        }
    };
    match entry_type {
        "article" => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.trim().is_empty(), "title");
            require(
                lit.publication.as_ref().is_some_and(|publication| {
                    publication.publication_type == PublicationType::Journal
                }),
                "journal",
            );
            require(lit.year.is_some(), "year");
        }
        "book" => {
            require(
                !lit.authors.is_empty() || data.is_some_and(|data| !data.editors.is_empty()),
                "author or editor",
            );
            require(!lit.title.trim().is_empty(), "title");
            require(has_publisher, "publisher");
            require(lit.year.is_some(), "year");
        }
        "booklet" | "manual" => require(!lit.title.trim().is_empty(), "title"),
        "inbook" => {
            require(
                !lit.authors.is_empty() || data.is_some_and(|data| !data.editors.is_empty()),
                "author or editor",
            );
            require(!lit.title.trim().is_empty(), "title");
            require(lit.pages.is_some() || has("chapter"), "chapter or pages");
            require(has_publisher, "publisher");
            require(lit.year.is_some(), "year");
        }
        "incollection" => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.trim().is_empty(), "title");
            require(
                lit.publication.as_ref().is_some_and(|publication| {
                    publication.publication_type == PublicationType::Book
                }),
                "booktitle",
            );
            require(has_publisher, "publisher");
            require(lit.year.is_some(), "year");
        }
        "inproceedings" => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.trim().is_empty(), "title");
            require(
                lit.publication.as_ref().is_some_and(|publication| {
                    publication.publication_type == PublicationType::Conference
                }),
                "booktitle",
            );
            require(lit.year.is_some(), "year");
        }
        "mastersthesis" | "phdthesis" => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.trim().is_empty(), "title");
            require(has("school"), "school");
            require(lit.year.is_some(), "year");
        }
        "proceedings" => {
            require(!lit.title.trim().is_empty(), "title");
            require(lit.year.is_some(), "year");
        }
        "techreport" => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.trim().is_empty(), "title");
            require(has("institution"), "institution");
            require(lit.year.is_some(), "year");
        }
        "unpublished" => {
            require(!lit.authors.is_empty(), "author");
            require(!lit.title.trim().is_empty(), "title");
            require(has("note"), "note");
        }
        _ => {}
    }
    missing
}

fn citation_keys(items: &[Literature]) -> Result<Vec<String>> {
    let mut bases = BTreeMap::<String, Vec<usize>>::new();
    let mut ids = HashSet::new();
    for (index, lit) in items.iter().enumerate() {
        if !ids.insert(lit.id.as_str()) {
            bail!("Cannot export duplicate literature ID '{}'", lit.id);
        }
        let mut name = lit
            .authors
            .first()
            .map(|author| {
                author
                    .last_name
                    .chars()
                    .filter(|character| character.is_alphabetic())
                    .flat_map(char::to_lowercase)
                    .collect::<String>()
            })
            .unwrap_or_default();
        if let Some(first) = name.chars().next() {
            name.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
        }
        if name.is_empty() {
            name = "Unknown".into();
        }
        bases
            .entry(format!("{name}{}", lit.year.unwrap_or(0)))
            .or_default()
            .push(index);
    }

    let mut keys = vec![String::new(); items.len()];
    let mut used = bases.keys().cloned().collect::<HashSet<_>>();
    for (base, indexes) in bases {
        if indexes.len() == 1 {
            keys[indexes[0]] = base;
        } else {
            let mut indexes = indexes;
            indexes.sort_unstable_by(|left, right| items[*left].id.cmp(&items[*right].id));
            let mut suffix = 0usize;
            for index in indexes {
                loop {
                    let candidate = format!("{base}{}", key_suffix(suffix));
                    suffix += 1;
                    if used.insert(candidate.clone()) {
                        keys[index] = candidate;
                        break;
                    }
                }
            }
        }
    }
    Ok(keys)
}

fn key_suffix(mut index: usize) -> String {
    let mut characters = Vec::new();
    loop {
        characters.push((b'a' + (index % 26) as u8) as char);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    characters.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{Author, BibtexSource};

    fn literature(id: &str, title: &str, entry_type: &str) -> Literature {
        let mut item = models::constructors::create_literature(id, title, LiteratureType::Other);
        let mut data = BibtexData::from_legacy_type("other");
        data.entry_type = Some(entry_type.into());
        data.legacy_type = None;
        data.type_certainty = Some("source".into());
        item.bibtex_data = Some(data);
        item
    }

    fn export(items: &[Literature]) -> String {
        BibTeXExporter.export_to_string(items, false).unwrap()
    }

    #[test]
    fn linked_publication_determines_export_category() {
        let mut item = literature("paper", "A Paper", "article");
        item.publication = Some(models::constructors::create_publication(
            "Conference on Testing",
            PublicationType::Conference,
        ));
        let output = export(&[item.clone()]);
        assert!(output.starts_with("@inproceedings{"), "{output}");
        assert!(
            output.contains("booktitle = {Proceedings of the Conference on Testing}"),
            "{output}"
        );

        item.publication.as_mut().unwrap().publication_type = PublicationType::Journal;
        item.bibtex_data.as_mut().unwrap().entry_type = Some("inproceedings".into());
        let output = export(&[item]);
        assert!(output.starts_with("@article{"), "{output}");
        assert!(
            output.contains("journal = {Conference on Testing}"),
            "{output}"
        );
    }

    #[test]
    fn writes_type_specific_fields_and_never_turns_proceedings_into_papers() {
        let mut paper = literature("paper", "A Paper", "inproceedings");
        paper.authors = vec![Author {
            id: "author".into(),
            last_name: "Smith".into(),
            first_name: "Jane".into(),
            middle_name: None,
            is_dirty: false,
            is_deleted: false,
            version: 1,
            created_at: 0,
            updated_at: 0,
        }];
        paper.publication = Some(models::constructors::create_publication(
            "International Conference on Testing",
            PublicationType::Conference,
        ));
        paper.year = Some(2024);
        paper
            .bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("publisher".into(), "Press".into());

        let mut proceedings = literature("proceedings", "Proceedings Title", "proceedings");
        proceedings.year = Some(2024);
        let output = export(&[paper, proceedings]);
        assert!(output.contains("@inproceedings{Smith2024,"));
        assert!(
            output.contains("booktitle = {Proceedings of the International Conference on Testing}")
        );
        assert!(output.contains("publisher = {Press}"));
        assert!(output.contains("@proceedings{Unknown2024,"));
        assert!(!output.contains("journal ="));
        assert_eq!(output.matches("booktitle =").count(), 1);
        assert!(output.contains("title = {Proceedings Title}"));
    }

    #[test]
    fn merges_arxiv_note_and_keeps_only_nonempty_fields() {
        let mut item = literature("preprint", "A Preprint", "misc");
        item.year = Some(2021);
        item.arxiv_id = Some("2012.08565".into());
        item.bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("note".into(), "Technical report".into());
        item.bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("howpublished".into(), "".into());
        item.bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("key".into(), "sort-key".into());

        let output = export(&[item]);
        assert!(output.contains("year = {2021}"));
        assert!(output.contains("note = {Technical report; arXiv: 2012.08565}"));
        assert!(output.contains("key = {sort-key}"));
        assert!(!output.contains("howpublished ="));
        assert_eq!(output.matches("arXiv:").count(), 1);
    }

    #[test]
    fn duplicate_keys_are_deterministic_by_literature_id() {
        let mut first = literature("work-z", "First", "article");
        first.authors = vec![models::constructors::create_author("Smith", "Jane")];
        first.year = Some(2024);
        let mut second = literature("work-a", "Second", "article");
        second.authors = first.authors.clone();
        second.year = Some(2024);

        let original = export(&[first.clone(), second.clone()]);
        let reordered = export(&[second, first]);
        assert!(original.contains("@article{Smith2024a,\n"));
        assert!(original.contains("@article{Smith2024b,\n"));
        for title in ["First", "Second"] {
            let original_key = original
                .split("@article{")
                .find(|entry| entry.contains(&format!("title = {{{title}}}")))
                .unwrap()
                .split(',')
                .next()
                .unwrap();
            let reordered_key = reordered
                .split("@article{")
                .find(|entry| entry.contains(&format!("title = {{{title}}}")))
                .unwrap()
                .split(',')
                .next()
                .unwrap();
            assert_eq!(original_key, reordered_key);
        }
    }

    #[test]
    fn preserves_raw_expressions_only_while_their_semantics_match() {
        let mut item = literature("raw", "{GPU} and {iPhone}", "article");
        item.bibtex_data.as_mut().unwrap().source = Some(BibtexSource {
            expressions: BTreeMap::from([(
                "title".into(),
                models::BibtexExpression {
                    expression: r#"{{GPU} and {iPhone}}"#.into(),
                    value_fingerprint: crate::bibtex::fingerprint(&item.title),
                    valid: true,
                    dependencies: Vec::new(),
                },
            )]),
            ..Default::default()
        });
        let output = export(&[item.clone()]);
        assert!(output.contains(r#"title = {{GPU} and {iPhone}},"#));

        item.title = "Edited title".into();
        let edited = export(&[item]);
        assert!(edited.contains("title = {Edited title}"));
        assert!(!edited.contains(r#"title = {{GPU} and {iPhone}}"#));
    }

    #[test]
    fn rejects_injected_source_expressions_and_exports_the_semantic_value() {
        let mut item = literature("untrusted", "Safe title", "article");
        item.bibtex_data.as_mut().unwrap().source = Some(BibtexSource {
            expressions: BTreeMap::from([(
                "title".into(),
                models::BibtexExpression {
                    expression: "{Other title}, author={Injected}".into(),
                    value_fingerprint: crate::bibtex::fingerprint("Safe title"),
                    valid: true,
                    dependencies: Vec::new(),
                },
            )]),
            ..Default::default()
        });

        let output = export(&[item]);
        assert!(output.contains("title = {Safe title}"));
        assert!(!output.contains("Injected"));
    }

    #[test]
    fn escapes_latex_special_characters_and_warns_about_missing_required_values() {
        let mut item = literature("special", "A & B 100%_ready", "article");
        item.title = "A & B 100%_ready".into();
        let output = export(&[item]);
        assert!(output.contains("% WARNING: missing required BibTeX field: author"));
        assert!(output.contains("% WARNING: missing required BibTeX field: journal"));
        assert!(output.contains("title = {A \\& B 100\\%\\_ready}"));
    }

    #[test]
    fn normalizes_page_range_to_bibtex_double_hyphen() {
        let mut item = literature("pages", "A Paper", "article");
        item.pages = Some("12-19".into());
        let output = export(&[item]);
        assert!(output.contains("pages = {12--19}"));
    }
}
