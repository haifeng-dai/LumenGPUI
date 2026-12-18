use serde::{Deserialize, Serialize};

use crate::{Author, Literature, LiteratureType, constructors};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedItem {
    pub id: String,
    pub title: String,
    pub authors: Vec<Author>,
    pub year: Option<i32>,
    pub literature_type: LiteratureType,
    pub journal: Option<String>,
    pub publisher: Option<String>,
    pub abstract_text: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub feed_id: String,
    pub added_at: String,
    pub published_at: Option<String>,
    pub is_read: bool,
    pub is_added_to_library: bool,
    pub is_dirty: bool,
    pub is_deleted: bool,
    pub version: i32,
    pub updated_at: i64,
}

impl FeedItem {
    /// Convert a feed item to the literature model for shared
    /// metadata formatting and detail rendering.
    pub fn as_literature(&self) -> Literature {
        let mut literature = constructors::create_literature(&self.id, &self.title);
        literature.authors = self.authors.clone();
        literature.year = self.year.or_else(|| {
            self.published_at.as_deref().and_then(|value| {
                value
                    .split(|c: char| !c.is_ascii_digit())
                    .find(|part| part.len() == 4)
                    .and_then(|year| year.parse().ok())
            })
        });
        literature.abstract_text = self.abstract_text.clone();
        literature.doi = self.doi.clone();
        literature.url = self.url.clone();
        literature.volume = self.volume.clone();
        literature.issue = self.issue.clone();
        literature.pages = self.pages.clone();

        if let Some(name) = self.journal.clone().or_else(|| self.publisher.clone()) {
            let mut publication =
                constructors::create_publication(name, self.literature_type.as_publication_type());
            publication.publisher = self.publisher.clone();
            literature.publication = Some(publication);
        }
        literature
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FeedType {
    Journal,
    Conference,
    Rss,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Feed {
    pub id: String,
    pub name: String,
    /// 订阅源在 RSS/Atom 中声明的频道标题（如 "Nature Communications"）。
    /// 优先于 `name` 展示；为空时回退到 `name`。
    pub title: Option<String>,
    pub feed_type: FeedType,
    pub url: Option<String>,
    pub unread_count: usize,
    pub total_count: usize,
    pub update_interval: u32,
    pub last_updated_at: Option<String>,
    pub is_dirty: bool,
    pub is_deleted: bool,
    pub version: i32,
    pub created_at: i64,
    pub updated_at: i64,
}
