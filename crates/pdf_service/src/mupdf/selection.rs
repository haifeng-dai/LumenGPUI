//! Turning a pointer position into selected text and highlight rectangles.
//!
//! All geometry here is **pure**: no signals, no views, no AppKit. The UI layer
//! converts a pointer position into PDF page space (see [`display_to_page`]),
//! then asks this module which characters were hit and what to draw. Keeping it
//! pure is what makes drag-selection testable without a running host.
//!
//! `TextLine.chars` and `line.text` are one-for-one, so a character index is a
//! valid offset into the line's text. We build strings from `chars[i].ch`
//! rather than slicing `line.text`, because a `String` index is a byte offset
//! and would be wrong for any non-ASCII paper.

use super::text::PageText;
use models::TextRange;

/// A character address on a page. Ordered so two endpoints can be swapped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct CharPos {
    pub line: usize,
    pub char: usize,
}

/// What a completed selection contains. `rects` are fractions of the rendered
/// page (`[x, y, w, h]`, origin top-left), ready to multiply by the laid-out
/// box at any zoom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub start: Option<CharPos>,
    pub end: Option<CharPos>,
    pub text: String,
    pub rects: Vec<[f32; 4]>,
}

/// Invert the page's display affine, so a point in **display space** (top-left
/// origin, y down, rotation included) becomes **PDF page space** (bottom-left
/// origin, y up) — the space `TextChar` boxes live in.
///
/// `display` is `[a, b, c, d, e, f]`:
/// `x' = a*x + c*y + e`, `y' = b*x + d*y + f`.
pub fn display_to_page(display: [f32; 6], x: f32, y: f32) -> Option<(f32, f32)> {
    let [a, b, c, d, e, f] = display;
    let determinant = a * d - b * c;
    if determinant == 0.0 || !determinant.is_finite() {
        return None;
    }
    let dx = x - e;
    let dy = y - f;
    let page_x = (d * dx - c * dy) / determinant;
    let page_y = (a * dy - b * dx) / determinant;
    (page_x.is_finite() && page_y.is_finite()).then_some((page_x, page_y))
}

/// Map a point inside a laid-out page box to display space, then to page space.
pub fn view_to_page(
    page: &PageText,
    x: f32,
    y: f32,
    box_width: f32,
    box_height: f32,
) -> Option<(f32, f32)> {
    let (page_width, page_height) = page.page_size;
    if box_width <= 0.0 || box_height <= 0.0 || page_width <= 0.0 || page_height <= 0.0 {
        return None;
    }
    let display_x = x / box_width * page_width;
    let display_y = y / box_height * page_height;
    display_to_page(page.display, display_x, display_y)
}

/// The nearest visible character whose box contains the pointer. Selection
/// starts only on actual text, matching the legacy MuPDF reader.
pub fn hit_char(page: &PageText, x: f32, y: f32) -> Option<CharPos> {
    characters(page)
        .filter(|(_, ch)| {
            !ch.ch.is_whitespace() && x >= ch.x && x <= ch.right() && y >= ch.y && y <= ch.top()
        })
        .min_by(|(_, a), (_, b)| {
            let distance = |ch: &super::text::TextChar| {
                (x - (ch.x + ch.width / 2.0)).powi(2) + (y - (ch.y + ch.height / 2.0)).powi(2)
            };
            distance(a).total_cmp(&distance(b))
        })
        .map(|(pos, _)| pos)
}

/// Once dragging has started, snap to the closest visible character. This
/// permits crossing whitespace, columns, and page gaps without losing the end.
pub fn nearest_char(page: &PageText, x: f32, y: f32) -> Option<CharPos> {
    characters(page)
        .filter(|(_, ch)| !ch.ch.is_whitespace())
        .min_by(|(_, a), (_, b)| {
            let distance = |ch: &super::text::TextChar| {
                let dx = (ch.x - x).max(0.0).max(x - ch.right());
                let dy = (ch.y - y).max(0.0).max(y - ch.top());
                dx.mul_add(dx, dy * dy)
            };
            distance(a).total_cmp(&distance(b))
        })
        .map(|(pos, _)| pos)
}

fn characters(page: &PageText) -> impl Iterator<Item = (CharPos, &super::text::TextChar)> {
    page.lines.iter().enumerate().flat_map(|(line, data)| {
        data.chars
            .iter()
            .enumerate()
            .map(move |(char, ch)| (CharPos { line, char }, ch))
    })
}

/// Build a selection between two character positions, in either drag direction.
///
/// `end` is **inclusive** — dragging onto a character selects it. Lines between
/// the endpoints are selected whole, and a newline is inserted between lines,
/// which is what a translator or a chat quote expects.
pub fn selection_between(page: &PageText, a: CharPos, b: CharPos) -> Selection {
    let (start, end) = if a <= b { (a, b) } else { (b, a) };
    if start.line >= page.lines.len() {
        return Selection::default();
    }
    let mut text = String::new();
    let mut rects = Vec::new();
    let mut previous: Option<(f32, f32)> = None;

    for line_index in start.line..=end.line.min(page.lines.len().saturating_sub(1)) {
        let Some(line) = page.lines.get(line_index) else {
            break;
        };
        if line.chars.is_empty() {
            continue;
        }
        let last = line.chars.len() - 1;
        let first = if line_index == start.line {
            start.char.min(last)
        } else {
            0
        };
        let stop = if line_index == end.line {
            end.char.min(last)
        } else {
            last
        };
        if first > stop {
            continue;
        }

        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut bottom = f32::INFINITY;
        let mut top = f32::NEG_INFINITY;
        for character in &line.chars[first..=stop] {
            let char_top = character.top();
            if let Some((previous_top, previous_height)) = previous {
                let threshold = previous_height.max(character.height).max(1.0) * 0.5;
                if (char_top - previous_top).abs() > threshold {
                    text.push('\n');
                }
            }
            previous = Some((char_top, character.height));
            text.push(character.ch);
            if character.ch.is_whitespace() {
                continue;
            }
            left = left.min(character.x);
            right = right.max(character.right());
            bottom = bottom.min(character.y);
            top = top.max(character.top());
        }
        if left.is_finite()
            && let Some(rect) = page.display_fraction(left, bottom, right - left, top - bottom)
        {
            rects.push(rect);
        }
    }

    Selection {
        start: Some(start),
        end: Some(end),
        text,
        rects,
    }
}

/// Build the display rectangles for one page segment of a persisted inclusive
/// text range. Range offsets use MuPDF's flattened structured-text character
/// order, so this depends on each line retaining every character slot.
pub fn selection_for_range(page: &PageText, range: &TextRange, page_number: u16) -> Selection {
    let end_page = range.end_page_or();
    if page_number < range.start_page || page_number > end_page {
        return Selection::default();
    }
    let offsets = page
        .lines
        .iter()
        .scan(0usize, |offset, line| {
            let start = *offset;
            *offset = offset.saturating_add(line.chars.len());
            Some((start, *offset))
        })
        .collect::<Vec<_>>();
    let total = offsets.last().map_or(0, |(_, end)| *end);
    if total == 0 {
        return Selection::default();
    }
    let start_offset = if page_number == range.start_page {
        range.start_char
    } else {
        0
    };
    let end_offset = if page_number == end_page {
        range.end_char
    } else {
        total - 1
    };
    if start_offset > end_offset || end_offset >= total {
        return Selection::default();
    }
    let position = |offset: usize| {
        offsets
            .iter()
            .enumerate()
            .find(|(_, (start, end))| offset >= *start && offset < *end)
            .map(|(line, (start, _))| CharPos {
                line,
                char: offset - start,
            })
    };
    let (Some(start), Some(end)) = (position(start_offset), position(end_offset)) else {
        return Selection::default();
    };
    selection_between(page, start, end)
}

/// The word around a position (double-click / double-tap).
///
/// Consecutive letters, digits and `_` form one word. A CJK character or a
/// punctuation mark is its own word, which keeps double-click useful in Chinese
/// papers without needing a dictionary.
#[cfg(test)]
pub fn word_at(page: &PageText, at: CharPos) -> Option<(CharPos, CharPos)> {
    let line = page.lines.get(at.line)?;
    if line.chars.is_empty() {
        return None;
    }
    let index = at.char.min(line.chars.len() - 1);
    // `is_alphanumeric` includes CJK ideographs. Without this, a double click
    // on a Chinese sentence would swallow the whole run as one "word".
    let is_word = |ch: char| (ch.is_alphanumeric() || ch == '_') && !is_cjk(ch);
    let current = line.chars[index].ch;

    if !is_word(current) {
        return Some((
            CharPos {
                line: at.line,
                char: index,
            },
            CharPos {
                line: at.line,
                char: index,
            },
        ));
    }
    let mut first = index;
    while first > 0 && is_word(line.chars[first - 1].ch) {
        first -= 1;
    }
    let mut last = index;
    while last + 1 < line.chars.len() && is_word(line.chars[last + 1].ch) {
        last += 1;
    }
    Some((
        CharPos {
            line: at.line,
            char: first,
        },
        CharPos {
            line: at.line,
            char: last,
        },
    ))
}

/// Ideographs, kana and hangul: scripts written without spaces, where a
/// double click should pick one character rather than a whole sentence.
#[cfg(test)]
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        | 0x3040..=0x30FF | 0xAC00..=0xD7AF)
}

#[cfg(test)]
mod tests {
    use super::super::text::{TextChar, TextLine};
    use super::*;

    /// A 200×100 page. `display` is the plain y-flip, so display and page
    /// space differ only in the direction of y.
    fn fixture() -> PageText {
        let line = |y: f32, words: &str| {
            let mut chars = Vec::new();
            for (index, ch) in words.chars().enumerate() {
                chars.push(TextChar {
                    ch,
                    x: 10.0 + index as f32 * 10.0,
                    y,
                    width: 9.0,
                    height: 12.0,
                    baseline: y + 2.0,
                    size: 12.0,
                });
            }
            let width = chars.last().map_or(0.0, |c| c.right() - 10.0);
            TextLine {
                text: words.to_owned(),
                chars,
                x: 10.0,
                y,
                width,
                height: 12.0,
                baseline: y + 2.0,
            }
        };
        PageText {
            lines: vec![line(70.0, "Hello hayro"), line(40.0, "第二行 text")],
            text: String::new(),
            display: [1.0, 0.0, 0.0, -1.0, 0.0, 100.0],
            page_size: (200.0, 100.0),
        }
    }

    fn pos(line: usize, char: usize) -> CharPos {
        CharPos { line, char }
    }

    #[test]
    fn a_view_point_maps_back_through_the_display_transform() {
        let page = fixture();
        // Top-left quarter of a 400×200 box → display (50, 25) → page (50, 75).
        assert_eq!(
            view_to_page(&page, 100.0, 50.0, 400.0, 200.0),
            Some((50.0, 75.0))
        );
        // A singular transform cannot be inverted; fail rather than divide by 0.
        assert_eq!(
            display_to_page([0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.0, 1.0),
            None
        );
    }

    #[test]
    fn a_click_inside_a_glyph_hits_that_character() {
        let page = fixture();
        // "Hello hayro" starts at x=10, 10 points per character, y 70..82.
        assert_eq!(hit_char(&page, 24.0, 76.0), Some(pos(0, 1)));
        assert_eq!(hit_char(&page, 12.0, 76.0), Some(pos(0, 0)));
    }

    #[test]
    fn a_click_between_lines_snaps_to_the_nearest_one() {
        let page = fixture();
        // y=63 is between the first line (70..82) and second (40..52), and
        // nearer to the first. A strict containment test would find nothing.
        assert_eq!(hit_char(&page, 15.0, 63.0), None);
        assert_eq!(nearest_char(&page, 15.0, 63.0), Some(pos(0, 0)));
        assert_eq!(hit_char(&page, 15.0, 45.0), Some(pos(1, 0)));
    }

    #[test]
    fn a_single_line_selection_keeps_the_characters_and_one_rect() {
        let page = fixture();
        let selection = selection_between(&page, pos(0, 0), pos(0, 4));
        assert_eq!(selection.text, "Hello");
        assert_eq!(selection.rects.len(), 1);
        // x 10..59, y 70..82 on a 200×100 page, flipped: top = 100-82 = 18.
        let rect = selection.rects[0];
        assert!((rect[0] - 0.05).abs() < 1e-5);
        assert!((rect[1] - 0.18).abs() < 1e-5);
        assert!((rect[2] - 0.245).abs() < 1e-5);
        assert!((rect[3] - 0.12).abs() < 1e-5);
    }

    #[test]
    fn a_drag_backwards_and_a_multi_line_drag_both_normalize() {
        let page = fixture();
        let forward = selection_between(&page, pos(0, 6), pos(1, 2));
        let backward = selection_between(&page, pos(1, 2), pos(0, 6));
        assert_eq!(forward, backward);
        assert_eq!(forward.text, "hayro\n第二行");
        assert_eq!(forward.rects.len(), 2, "one highlight rectangle per line");
    }

    #[test]
    fn non_ascii_characters_are_selected_by_index_not_byte_offset() {
        let page = fixture();
        let selection = selection_between(&page, pos(1, 0), pos(1, 2));
        assert_eq!(
            selection.text, "第二行",
            "a String byte range would panic here"
        );
    }

    #[test]
    fn double_click_picks_the_whole_word_but_not_the_punctuation() {
        let page = fixture();
        assert_eq!(word_at(&page, pos(0, 2)), Some((pos(0, 0), pos(0, 4))));
        assert_eq!(word_at(&page, pos(0, 7)), Some((pos(0, 6), pos(0, 10))));
        // A CJK character is its own word.
        assert_eq!(word_at(&page, pos(1, 1)), Some((pos(1, 1), pos(1, 1))));
    }

    #[test]
    fn an_out_of_range_endpoint_is_clamped_to_the_line() {
        let page = fixture();
        let selection = selection_between(&page, pos(0, 0), pos(0, 999));
        assert_eq!(selection.text, "Hello hayro");
        assert_eq!(
            selection_between(&page, pos(99, 0), pos(99, 1)),
            Selection::default()
        );
    }
}
