use models::{LiteratureType, constructors::create_literature};
use services::query::SearchEngine;
use services::query::data::get_feed_items;
use std::sync::Arc;

#[test]
fn searches_identifiers_and_tag_names() {
    let mut doi = create_literature("doi", "First", LiteratureType::Article);
    doi.doi = Some("10.1234/Example".into());
    let mut arxiv = create_literature("arxiv", "Second", LiteratureType::Article);
    arxiv.arxiv_id = Some("2310.12345".into());
    let mut url = create_literature("url", "Third", LiteratureType::Article);
    url.url = Some("https://Example.org/Research".into());
    let mut tag = create_literature("tag", "Fourth", LiteratureType::Article);
    tag.tags = vec!["Machine Learning".into()];
    let items: Vec<_> = [doi, arxiv, url, tag].into_iter().map(Arc::new).collect();

    for (query, expected) in [
        ("  10.1234/EXAMPLE  ", "doi"),
        ("2310.12345", "arxiv"),
        ("EXAMPLE.ORG/research", "url"),
        ("LEARNING", "tag"),
        ("FIRST", "doi"),
    ] {
        let results = SearchEngine::search(query, &items);
        assert_eq!(results.len(), 1, "query: {query}");
        assert_eq!(results[0].id, expected);
    }
    assert!(SearchEngine::search("not found", &items).is_empty());
}

#[test]
fn searches_feed_fields_within_selected_subscription() {
    let mut first =
        models::constructors::create_feed_item("first", "Distributed Systems", "feed-a");
    first
        .authors
        .push(models::constructors::create_author("Smith", "Alice"));
    first.journal = Some("Nature Computing".into());
    first.publisher = Some("Springer".into());
    first.doi = Some("10.1234/Example".into());
    first.url = Some("https://example.org/paper".into());
    let mut second =
        models::constructors::create_feed_item("second", "Distributed Systems", "feed-b");
    second.is_read = true;
    let items: Vec<_> = [first, second].into_iter().map(Arc::new).collect();
    for query in [
        "distributed",
        "ALICE SMITH",
        "NATURE",
        "springer",
        "10.1234/example",
        "EXAMPLE.ORG",
    ] {
        let scope = get_feed_items(&items, &Some("feed-a".into()));
        let results = SearchEngine::search_feed_items(query, scope);
        assert_eq!(results.len(), 1, "query: {query}");
        assert_eq!(results[0].id, "first");
    }
    let unread = get_feed_items(&items, &Some(models::ids::FEED_UNREAD.into()));
    assert_eq!(SearchEngine::search_feed_items("systems", unread).len(), 1);
    let all = get_feed_items(&items, &Some(models::ids::FEED_ALL.into()));
    assert_eq!(SearchEngine::search_feed_items("  ", all).len(), 2);
    let other_feed = get_feed_items(&items, &Some("feed-b".into()));
    assert!(SearchEngine::search_feed_items("smith", other_feed).is_empty());
}
