//! Text layer types and geometry for PDF pages.

/// One character with the box it occupies on the page, in page space.
#[derive(Clone, Debug, PartialEq)]
pub struct TextChar {
    pub ch: char,
    /// Left edge of the box.
    pub x: f32,
    /// Bottom edge of the box (descender side, y up).
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// The baseline this character sits on (page space, y up).
    pub baseline: f32,
    /// Em size in points, which is also roughly the cap height plus descender.
    pub size: f32,
}

impl TextChar {
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn top(&self) -> f32 {
        self.y + self.height
    }
}

/// A line of text: its characters, their text, and the union of their boxes.
///
/// `chars` and `text` line up one-for-one (spaces included), so an index into
/// one is an index into the other — that is what lets search results and
/// annotations address a character by offset.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub text: String,
    pub chars: Vec<TextChar>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Baseline of the line (page space, y up).
    pub baseline: f32,
}

/// Everything a page says, in page space.
#[derive(Clone, Debug, PartialEq)]
pub struct PageText {
    pub lines: Vec<TextLine>,
    /// The lines joined with `\n`, the plain text a translator or a search box
    /// wants first.
    pub text: String,
    /// Affine `[a, b, c, d, e, f]` from page space to the page's **display**
    /// space: origin at the rendered page's top-left corner, y growing downward,
    /// rotation included.
    pub display: [f32; 6],
    /// Size of the rendered page in points, which turns a display-space rect
    /// into the 0..1 fractions a view can scale by its own box.
    pub page_size: (f32, f32),
}

impl Default for PageText {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            text: String::new(),
            display: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            page_size: (1.0, 1.0),
        }
    }
}

impl PageText {
    /// Map a page-space rect to fractions of the rendered page: `[x, y, w, h]`
    /// in 0..1 with the origin at the top-left, which is what an overlay on the
    /// rendered page multiplies its own size by.
    ///
    /// Returns `None` for a degenerate page size.
    pub fn display_fraction(&self, x: f32, y: f32, w: f32, h: f32) -> Option<[f32; 4]> {
        let (page_width, page_height) = self.page_size;
        if page_width <= 0.0 || page_height <= 0.0 {
            return None;
        }
        let map = |px: f32, py: f32| {
            let [a, b, c, d, e, f] = self.display;
            (a * px + c * py + e, b * px + d * py + f)
        };
        let corners = [map(x, y), map(x + w, y), map(x, y + h), map(x + w, y + h)];
        let min_x = corners.iter().fold(f32::INFINITY, |acc, p| acc.min(p.0));
        let max_x = corners
            .iter()
            .fold(f32::NEG_INFINITY, |acc, p| acc.max(p.0));
        let min_y = corners.iter().fold(f32::INFINITY, |acc, p| acc.min(p.1));
        let max_y = corners
            .iter()
            .fold(f32::NEG_INFINITY, |acc, p| acc.max(p.1));
        if !min_x.is_finite() || !min_y.is_finite() {
            return None;
        }
        Some([
            min_x / page_width,
            min_y / page_height,
            ((max_x - min_x) / page_width).max(0.0),
            ((max_y - min_y) / page_height).max(0.0),
        ])
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StructuredPoint {
    pub x: f64,
    pub y: f64,
}

pub struct StructuredPageText {
    pub chars: Vec<[StructuredPoint; 4]>,
    pub text: Vec<(char, usize)>,
}

/// Direct MuPDF document wrapper for legacy structured-text coordinate extraction.
pub struct RawDocument(mupdf::Document);

impl RawDocument {
    pub fn open(path: &str) -> Result<Self, String> {
        let document =
            mupdf::Document::open(path).map_err(|error| format!("open PDF: {error:?}"))?;
        Ok(Self(document))
    }

    pub fn page_count(&self) -> Result<i32, String> {
        self.0
            .page_count()
            .map_err(|error| format!("page count: {error:?}"))
    }

    pub fn read_page(&self, page: u16) -> Result<StructuredPageText, String> {
        let page = self
            .0
            .load_page(i32::from(page))
            .map_err(|e| format!("load page: {e:?}"))?;
        let text = page
            .to_text_page(mupdf::TextPageFlags::empty())
            .map_err(|e| format!("extract text: {e:?}"))?;
        let mut chars = Vec::new();
        let mut text_chars = Vec::new();
        let mut line_index = 0usize;
        for block in text.blocks() {
            if block.r#type() != mupdf::text_page::TextBlockType::Text {
                continue;
            }
            for line in block.lines() {
                for ch in line.chars() {
                    let q = ch.quad();
                    chars.push([q.ul, q.ur, q.ll, q.lr].map(|p| StructuredPoint {
                        x: p.x.into(),
                        y: p.y.into(),
                    }));
                    text_chars.push((ch.char().unwrap_or(' '), line_index));
                }
                line_index += 1;
            }
        }
        Ok(StructuredPageText {
            chars,
            text: text_chars,
        })
    }
}
