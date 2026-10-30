use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter, Result};

/// Versioned, literature-owned BibTeX data; existing literature fields remain authoritative.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BibtexData {
    pub schema_version: u32,
    pub entry_type: Option<String>,
    pub legacy_type: Option<String>,
    pub type_certainty: Option<String>,
    #[serde(default)]
    pub editors: Vec<BibtexEditor>,
    #[serde(default)]
    pub fields: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub unknown_fields: std::collections::BTreeMap<String, BibtexUnknownField>,
    pub source: Option<BibtexSource>,
}

/// A field outside the known BibTeX and application fields.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BibtexUnknownField {
    pub value: String,
}

/// Import provenance; saved expressions are only usable while their values and dependencies match.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct BibtexSource {
    pub citation_key: Option<String>,
    pub original_booktitle: Option<String>,
    #[serde(default)]
    pub expressions: std::collections::BTreeMap<String, BibtexExpression>,
    #[serde(default)]
    pub macros: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub references: std::collections::BTreeMap<String, String>,
    /// Resolved source fields that do not belong to this entry type's primary model fields.
    #[serde(default)]
    pub retained_fields: std::collections::BTreeMap<String, String>,
    pub author_identity: Option<BibtexAuthorIdentity>,
}

impl BibtexSource {
    /// Keep the original text, but stop treating it as the current field value.
    pub fn invalidate(&mut self, field: &str) {
        for (name, expression) in &mut self.expressions {
            if name.eq_ignore_ascii_case(field) {
                expression.valid = false;
            }
        }
        if field.eq_ignore_ascii_case("author")
            && let Some(identity) = self.author_identity.as_mut()
        {
            identity.valid = false;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BibtexExpression {
    pub expression: String,
    pub value_fingerprint: String,
    #[serde(default = "bibtex_source_valid")]
    pub valid: bool,
    #[serde(default)]
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BibtexAuthorIdentity {
    pub authors_fingerprint: String,
    pub expression: String,
    #[serde(default = "bibtex_source_valid")]
    pub valid: bool,
}

fn bibtex_source_valid() -> bool {
    true
}

/// An editor is scoped to a single work and may be an organisation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum BibtexEditor {
    Person {
        family: String,
        given: Option<String>,
        middle: Option<String>,
        prefix: Option<String>,
        suffix: Option<String>,
        source: Option<String>,
    },
    Organization {
        name: String,
        source: Option<String>,
    },
    Unresolved {
        source: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum ReadingStatus {
    #[default]
    Unread,
    ToRead,
    Reading,
    Read,
}

impl Display for ReadingStatus {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            ReadingStatus::Unread => write!(f, "Unread"),
            ReadingStatus::ToRead => write!(f, "ToRead"),
            ReadingStatus::Reading => write!(f, "Reading"),
            ReadingStatus::Read => write!(f, "Read"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum LiteratureType {
    #[default]
    #[serde(rename = "article")]
    Article,
    #[serde(rename = "book")]
    Book,
    #[serde(rename = "conference")]
    Conference,
    #[serde(rename = "thesis")]
    Thesis,
    #[serde(rename = "preprint")]
    Preprint,
    #[serde(rename = "technical_report")]
    TechnicalReport,
    #[serde(rename = "webpage")]
    Webpage,
    #[serde(rename = "other")]
    Other,
}

impl BibtexData {
    pub fn set_publisher(&mut self, publisher: Option<String>) {
        self.fields
            .retain(|name, _| !name.eq_ignore_ascii_case("publisher"));
        if let Some(value) = publisher.filter(|value| !value.trim().is_empty()) {
            self.fields.insert("publisher".into(), value);
        }
    }

    /// Reject ambiguous field ownership before saving or using a record.
    pub fn validate(&self) -> std::result::Result<(), &'static str> {
        if self.schema_version != 1 {
            return Err("unsupported BibTeX data version");
        }
        let reserved = [
            "author",
            "editor",
            "title",
            "journal",
            "booktitle",
            "publisher",
            "year",
            "month",
            "day",
            "volume",
            "number",
            "pages",
            "chapter",
            "series",
            "address",
            "edition",
            "organization",
            "school",
            "institution",
            "howpublished",
            "note",
            "type",
            "key",
            "crossref",
            "xdata",
            "issue",
            "annote",
            "doi",
            "url",
            "eprint",
            "archiveprefix",
            "primaryclass",
            "abstract",
            "arxiv_id",
        ];
        let mut names = std::collections::HashSet::new();
        for name in self.fields.keys() {
            let lower = name.to_ascii_lowercase();
            if [
                "author",
                "editor",
                "title",
                "journal",
                "year",
                "month",
                "day",
                "volume",
                "number",
                "pages",
                "doi",
                "url",
                "abstract",
                "arxiv_id",
                "booktitle",
                "crossref",
                "xdata",
                "issue",
            ]
            .contains(&lower.as_str())
            {
                return Err("BibTeX field conflicts with an authoritative literature field");
            }
            if name.is_empty() || !names.insert(lower) {
                return Err("duplicate or empty BibTeX field name");
            }
        }
        for name in self.unknown_fields.keys() {
            let lower = name.to_ascii_lowercase();
            if name.is_empty() || reserved.contains(&lower.as_str()) || !names.insert(lower) {
                return Err("unknown BibTeX field conflicts with another field");
            }
        }
        if self.source.as_ref().is_some_and(|source| {
            source
                .retained_fields
                .keys()
                .any(|name| !matches!(name.to_ascii_lowercase().as_str(), "journal" | "booktitle"))
        }) {
            return Err("retained source field is not supported");
        }
        Ok(())
    }

    /// Legacy type projection for existing consumers; the BibTeX entry type remains authoritative.
    pub fn legacy_projection(&self) -> LiteratureType {
        if self.entry_type.as_deref() == Some("misc") {
            match self.legacy_type.as_deref() {
                Some("preprint") => return LiteratureType::Preprint,
                Some("webpage") => return LiteratureType::Webpage,
                _ => return LiteratureType::Other,
            }
        }
        match self.entry_type.as_deref() {
            Some("article") => LiteratureType::Article,
            Some("book" | "booklet" | "inbook" | "incollection") => LiteratureType::Book,
            Some("inproceedings" | "conference" | "proceedings") => LiteratureType::Conference,
            Some("mastersthesis" | "phdthesis" | "thesis") => LiteratureType::Thesis,
            Some("techreport") => LiteratureType::TechnicalReport,
            Some("online" | "electronic" | "www") => LiteratureType::Webpage,
            Some(_) => LiteratureType::Other,
            None => self
                .legacy_type
                .as_deref()
                .and_then(LiteratureType::from_str)
                .unwrap_or(LiteratureType::Other),
        }
    }

    /// Construct an explicit compatibility representation for an existing category.
    pub fn from_legacy_type(kind: &str) -> Self {
        let (entry_type, certainty) = match kind {
            "article" => (Some("article"), "legacy_compatible"),
            "conference" => (Some("inproceedings"), "inferred"),
            "book" => (Some("book"), "inferred"),
            "technical_report" => (Some("techreport"), "legacy_compatible"),
            "preprint" | "webpage" => (Some("misc"), "legacy_category"),
            _ => (None, "unknown"),
        };
        Self {
            schema_version: 1,
            entry_type: entry_type.map(str::to_owned),
            legacy_type: Some(kind.to_owned()),
            type_certainty: Some(certainty.to_owned()),
            editors: Vec::new(),
            fields: Default::default(),
            unknown_fields: Default::default(),
            source: None,
        }
    }
}

impl Display for LiteratureType {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            LiteratureType::Article => write!(f, "Article"),
            LiteratureType::Book => write!(f, "Book"),
            LiteratureType::Conference => write!(f, "Conference"),
            LiteratureType::Thesis => write!(f, "Thesis"),
            LiteratureType::Preprint => write!(f, "Preprint"),
            LiteratureType::TechnicalReport => write!(f, "Technical Report"),
            LiteratureType::Webpage => write!(f, "Webpage"),
            LiteratureType::Other => write!(f, "Other"),
        }
    }
}

impl LiteratureType {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "article" => Some(Self::Article),
            "book" => Some(Self::Book),
            "conference" => Some(Self::Conference),
            "thesis" => Some(Self::Thesis),
            "preprint" => Some(Self::Preprint),
            "technical_report" => Some(Self::TechnicalReport),
            "webpage" => Some(Self::Webpage),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Article => "article",
            Self::Book => "book",
            Self::Conference => "conference",
            Self::Thesis => "thesis",
            Self::Preprint => "preprint",
            Self::TechnicalReport => "technical_report",
            Self::Webpage => "webpage",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Literature {
    pub id: String,
    pub title: String,
    pub authors: Vec<crate::Author>,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub day: Option<i32>,
    pub literature_type: LiteratureType,
    #[serde(default)]
    pub bibtex_data: Option<BibtexData>,
    pub publication: Option<crate::Publication>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub abstract_text: Option<String>,
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
    pub url: Option<String>,
    pub tags: Vec<String>,
    pub rating: i32,
    pub folder_ids: Vec<String>,
    pub attachments: Vec<crate::Attachment>,
    pub reading_status: ReadingStatus,
    pub is_dirty: bool,
    pub is_deleted: bool,
    pub version: i32,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Literature {
    /// Publisher belongs to the work; legacy records may still store it on the publication.
    pub fn publisher(&self) -> Option<&String> {
        match &self.bibtex_data {
            Some(data) => data
                .fields
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("publisher"))
                .map(|(_, value)| value),
            None => self
                .publication
                .as_ref()
                .and_then(|publication| publication.publisher.as_ref()),
        }
    }
}
