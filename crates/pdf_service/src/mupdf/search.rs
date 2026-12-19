//! Search the same flattened MuPDF character stream used by persisted ranges.
use super::selection::{CharPos, selection_between};
use super::text::PageText;

#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub page: usize,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub snippet: String,
    pub rect: [f32; 4],
    pub rects: Vec<[f32; 4]>,
}

pub struct SearchQuery {
    folded: Vec<char>,
}

impl SearchQuery {
    pub fn new(query: &str) -> Self {
        Self {
            folded: query.to_lowercase().chars().collect(),
        }
    }

    pub fn search_page(&self, page: usize, text: &PageText) -> Vec<SearchHit> {
        let chars: Vec<_> = text
            .lines
            .iter()
            .enumerate()
            .flat_map(|(line, item)| {
                item.chars
                    .iter()
                    .enumerate()
                    .map(move |(char, glyph)| (CharPos { line, char }, glyph.ch))
            })
            .collect();
        let count = self.folded.len();
        if count == 0 || count > chars.len() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for start in 0..=chars.len() - count {
            if !self.folded.iter().enumerate().all(|(offset, expected)| {
                chars[start + offset]
                    .1
                    .to_lowercase()
                    .next()
                    .unwrap_or('\0')
                    == *expected
            }) {
                continue;
            }
            let selection = selection_between(text, chars[start].0, chars[start + count - 1].0);
            let Some(rect) = selection.rects.first().copied() else {
                continue;
            };
            let from = start.saturating_sub(40);
            let to = (start + count + 40).min(chars.len());
            let snippet = chars[from..to].iter().map(|(_, ch)| *ch).collect();
            hits.push(SearchHit {
                page,
                line: chars[start].0.line,
                start,
                end: start + count,
                snippet,
                rect,
                rects: selection.rects,
            });
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::super::text::{TextChar, TextLine};
    use super::*;

    #[test]
    fn searches_flattened_mupdf_characters_across_lines_and_overlaps() {
        let line = |text: &str, y: f32| {
            let chars: Vec<_> = text
                .chars()
                .enumerate()
                .map(|(index, ch)| TextChar {
                    ch,
                    x: index as f32 * 10.0,
                    y,
                    width: 10.0,
                    height: 10.0,
                    baseline: y,
                    size: 10.0,
                })
                .collect();
            TextLine {
                text: text.into(),
                width: chars.len() as f32 * 10.0,
                chars,
                x: 0.0,
                y,
                height: 10.0,
                baseline: y,
            }
        };
        let text = PageText {
            lines: vec![line("ab", 70.0), line("aba", 50.0)],
            text: "ab\naba".into(),
            page_size: (100.0, 100.0),
            display: [1.0, 0.0, 0.0, -1.0, 0.0, 100.0],
        };
        let hits = SearchQuery::new("ABA").search_page(0, &text);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].start, hits[0].end), (0, 3));
        assert_eq!(hits[0].rects.len(), 2);
        assert_eq!((hits[1].start, hits[1].end), (2, 5));
    }
}
