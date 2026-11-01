use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PublicationType {
    #[serde(rename = "journal")]
    Journal,
    #[serde(rename = "conference")]
    Conference,
    #[serde(rename = "book")]
    Book,
    #[serde(rename = "book_chapter")]
    BookChapter,
    #[serde(rename = "book_part")]
    BookPart,
    #[serde(rename = "proceedings")]
    Proceedings,
    #[serde(rename = "booklet")]
    Booklet,
    #[serde(rename = "manual")]
    Manual,
    #[serde(rename = "masters_thesis")]
    MastersThesis,
    #[serde(rename = "phd_thesis")]
    PhdThesis,
    #[serde(rename = "technical_report")]
    TechnicalReport,
    #[serde(rename = "unpublished")]
    Unpublished,
    #[serde(rename = "preprint")]
    Preprint,
    #[serde(rename = "webpage")]
    Webpage,
    #[serde(rename = "other")]
    Other,
    #[serde(rename = "unknown")]
    Unknown,
}

impl PublicationType {
    pub const ALL: [Self; 16] = [
        Self::Journal,
        Self::Conference,
        Self::Book,
        Self::BookChapter,
        Self::BookPart,
        Self::Proceedings,
        Self::Booklet,
        Self::Manual,
        Self::MastersThesis,
        Self::PhdThesis,
        Self::TechnicalReport,
        Self::Unpublished,
        Self::Preprint,
        Self::Webpage,
        Self::Other,
        Self::Unknown,
    ];
    /// Interpret an imported BibTeX entry as a publication type.
    pub fn from_bibtex_entry_type(kind: &str) -> Self {
        match kind.to_ascii_lowercase().as_str() {
            "article" => Self::Journal,
            "inproceedings" | "conference" => Self::Conference,
            "book" => Self::Book,
            "incollection" => Self::BookChapter,
            "inbook" => Self::BookPart,
            "proceedings" => Self::Proceedings,
            "booklet" => Self::Booklet,
            "manual" => Self::Manual,
            "mastersthesis" => Self::MastersThesis,
            "phdthesis" => Self::PhdThesis,
            "techreport" => Self::TechnicalReport,
            "unpublished" => Self::Unpublished,
            "misc" => Self::Other,
            _ => Self::Unknown,
        }
    }

    /// Default BibTeX entry for this publication type.
    pub fn bibtex_entry_type(&self) -> Option<&'static str> {
        Some(match self {
            Self::Journal => "article",
            Self::Conference => "inproceedings",
            Self::Book => "book",
            Self::BookChapter => "incollection",
            Self::BookPart => "inbook",
            Self::Proceedings => "proceedings",
            Self::Booklet => "booklet",
            Self::Manual => "manual",
            Self::MastersThesis => "mastersthesis",
            Self::PhdThesis => "phdthesis",
            Self::TechnicalReport => "techreport",
            Self::Unpublished => "unpublished",
            Self::Preprint | Self::Webpage | Self::Other => "misc",
            Self::Unknown => return None,
        })
    }
}

impl Display for PublicationType {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            PublicationType::Journal => write!(f, "journal"),
            PublicationType::Conference => write!(f, "conference"),
            PublicationType::Book => write!(f, "book"),
            PublicationType::BookChapter => write!(f, "book_chapter"),
            PublicationType::BookPart => write!(f, "book_part"),
            PublicationType::Proceedings => write!(f, "proceedings"),
            PublicationType::Booklet => write!(f, "booklet"),
            PublicationType::Manual => write!(f, "manual"),
            PublicationType::MastersThesis => write!(f, "masters_thesis"),
            PublicationType::PhdThesis => write!(f, "phd_thesis"),
            PublicationType::TechnicalReport => write!(f, "technical_report"),
            PublicationType::Unpublished => write!(f, "unpublished"),
            PublicationType::Preprint => write!(f, "preprint"),
            PublicationType::Webpage => write!(f, "webpage"),
            PublicationType::Other => write!(f, "other"),
            PublicationType::Unknown => write!(f, "unknown"),
        }
    }
}

impl FromStr for PublicationType {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "journal" => Ok(PublicationType::Journal),
            "conference" => Ok(PublicationType::Conference),
            "book" => Ok(PublicationType::Book),
            "book_chapter" => Ok(PublicationType::BookChapter),
            "book_part" => Ok(PublicationType::BookPart),
            "proceedings" => Ok(PublicationType::Proceedings),
            "booklet" => Ok(PublicationType::Booklet),
            "manual" => Ok(PublicationType::Manual),
            "masters_thesis" => Ok(PublicationType::MastersThesis),
            "phd_thesis" => Ok(PublicationType::PhdThesis),
            "technical_report" => Ok(PublicationType::TechnicalReport),
            "unpublished" => Ok(PublicationType::Unpublished),
            "preprint" => Ok(PublicationType::Preprint),
            "webpage" => Ok(PublicationType::Webpage),
            "other" => Ok(PublicationType::Other),
            "unknown" => Ok(PublicationType::Unknown),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Publication {
    pub id: String,
    pub name: String,
    pub publication_type: PublicationType,
    pub abbreviation: Option<String>,
    /// Per-save user intent; never stored or synchronized.
    #[serde(skip)]
    pub abbreviation_override: bool,
    pub publisher: Option<String>,
    pub ccf_rank: Option<String>,
    pub jcr_rank: Option<String>,
    pub cas_rank: Option<String>,
    pub is_dirty: bool,
    pub is_deleted: bool,
    pub version: i32,
    pub created_at: i64,
    pub updated_at: i64,
}
