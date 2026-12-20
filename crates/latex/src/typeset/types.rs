use std::sync::Arc;

/// All layout dimensions returned in [`MathLayout`] are measured at this font size (pt/px).
pub const REFERENCE_FONT_SIZE: f32 = 16.0;

pub(crate) const MAX_INPUT_BYTES: usize = 4096;
pub(crate) const MIN_DIMENSION: f32 = 2.0;
pub(crate) const MAX_WIDTH: f32 = 4096.0;
pub(crate) const MAX_HEIGHT: f32 = 1024.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MathMode {
    Inline,
    Display,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MathMetrics {
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
}

#[derive(Debug, Clone)]
pub struct MathLayout {
    pub svg: Arc<str>,
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
}

impl MathLayout {
    /// Scale the reference layout metrics to a target font size without recompiling.
    #[must_use]
    pub fn metrics(&self, font_size: f32) -> MathMetrics {
        let scale = font_size / REFERENCE_FONT_SIZE;
        MathMetrics {
            width: self.width * scale,
            height: self.height * scale,
            baseline: self.baseline * scale,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MathError {
    #[error("empty formula")]
    Empty,

    #[error("formula too large")]
    InputTooLarge,

    #[error("LaTeX conversion failed: {0}")]
    Conversion(String),

    #[error("unsupported expression")]
    Unsupported,

    #[error("Typst compilation failed: {0}")]
    Compilation(String),

    #[error("missing font glyph")]
    MissingGlyph,

    #[error("invalid formula metrics")]
    InvalidMetrics,

    #[error("font initialization failed: {0}")]
    Font(String),
}
