//! 元数据获取来源（纯领域类型，services 与 UI 共享）

/// 获取元数据的来源
#[derive(Clone)]
pub enum FetchSource {
    ArXiv(String),
    Doi(String),
    Dblp(String),
    OpenAlexDoi(String),
    OpenAlexTitle(String),
}

/// Source for fetching and updating an existing literature's metadata.
#[derive(Clone, Debug, PartialEq)]
pub enum LiteratureFetchSource {
    ArXiv(String),
    Dblp(String),
    Doi(String),
    OpenAlex { doi: Option<String>, title: String },
}

impl From<FetchSource> for LiteratureFetchSource {
    fn from(source: FetchSource) -> Self {
        match source {
            FetchSource::ArXiv(id) => Self::ArXiv(id),
            FetchSource::Doi(doi) => Self::Doi(doi),
            FetchSource::Dblp(title) => Self::Dblp(title),
            FetchSource::OpenAlexDoi(doi) => Self::OpenAlex {
                doi: Some(doi),
                title: String::new(),
            },
            FetchSource::OpenAlexTitle(title) => Self::OpenAlex { doi: None, title },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_source_converts_to_literature_fetch_source() {
        assert_eq!(
            LiteratureFetchSource::from(FetchSource::ArXiv("2401.00001".into())),
            LiteratureFetchSource::ArXiv("2401.00001".into())
        );
        assert_eq!(
            LiteratureFetchSource::from(FetchSource::OpenAlexDoi("10.1000/1".into())),
            LiteratureFetchSource::OpenAlex {
                doi: Some("10.1000/1".into()),
                title: String::new(),
            }
        );
        assert_eq!(
            LiteratureFetchSource::from(FetchSource::OpenAlexTitle("Test".into())),
            LiteratureFetchSource::OpenAlex {
                doi: None,
                title: "Test".into(),
            }
        );
    }
}
