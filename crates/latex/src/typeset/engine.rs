use super::fonts::{discover_cjk_fallback_fonts, load_bundled_fonts};
use super::types::{
    MAX_HEIGHT, MAX_INPUT_BYTES, MAX_WIDTH, MIN_DIMENSION, MathError, MathLayout, MathMode,
};
use super::world::MathWorld;
use std::sync::Arc;
use typst::layout::{Frame, FrameItem, PagedDocument};
use typst::syntax::{SyntaxKind, SyntaxNode, parse_math};
use typst::visualize::Geometry;

const PRELUDE: &str = include_str!("prelude.typ");
const ALLOWED_HELPERS: &[&str] = &[
    "textmath",
    "textrm",
    "mitexsqrt",
    "mitexmathbf",
    "pmod",
    "stackrel",
    "aligned",
    "pmatrix",
    "bmatrix",
];

pub struct TypesetEngine {
    world: MathWorld,
    tried_system_fonts: bool,
}

impl TypesetEngine {
    pub fn new() -> Result<Self, MathError> {
        let fonts = load_bundled_fonts()?;
        Ok(Self {
            world: MathWorld::new(fonts),
            tried_system_fonts: false,
        })
    }

    pub fn render(&mut self, latex: &str, mode: MathMode) -> Result<MathLayout, MathError> {
        let trimmed = latex.trim();
        if trimmed.is_empty() {
            return Err(MathError::Empty);
        }
        if trimmed.len() > MAX_INPUT_BYTES {
            return Err(MathError::InputTooLarge);
        }

        let math = mitex::convert_math_no_macro(trimmed, None).map_err(MathError::Conversion)?;
        let math = math.trim();
        validate_converted_math(math)?;

        let body = match mode {
            MathMode::Display => format!("$ {math} $"),
            MathMode::Inline => format!("#box(width:0pt,height:0pt,fill:black)${math}$"),
        };
        self.world.set_source(format!("{PRELUDE}\n{body}"));

        let mut doc = self.compile_once()?;
        let frame = single_page_frame(&doc)?;

        if missing_glyph(frame) {
            if !self.tried_system_fonts {
                self.tried_system_fonts = true;
                let fallback = discover_cjk_fallback_fonts();
                if !fallback.is_empty() {
                    self.world.append_fonts(fallback);
                    doc = self.compile_once()?;
                }
            }
            let frame = single_page_frame(&doc)?;
            if missing_glyph(frame) {
                return Err(MathError::MissingGlyph);
            }
            return build_layout(frame, mode);
        }

        build_layout(frame, mode)
    }

    fn compile_once(&self) -> Result<PagedDocument, MathError> {
        typst::compile::<PagedDocument>(&self.world)
            .output
            .map_err(|errors| {
                let message = errors
                    .iter()
                    .map(|diag| diag.message.to_string())
                    .collect::<Vec<_>>()
                    .join("; ");
                MathError::Compilation(message)
            })
    }
}

fn single_page_frame(doc: &PagedDocument) -> Result<&Frame, MathError> {
    match doc.pages.as_slice() {
        [page] => Ok(&page.frame),
        _ => Err(MathError::InvalidMetrics),
    }
}

fn build_layout(frame: &Frame, mode: MathMode) -> Result<MathLayout, MathError> {
    let width = frame.width().to_pt() as f32;
    let height = frame.height().to_pt() as f32;
    let baseline = match mode {
        MathMode::Display => height,
        MathMode::Inline => baseline_marker(frame).ok_or(MathError::InvalidMetrics)?,
    };
    if !width.is_finite()
        || !height.is_finite()
        || !baseline.is_finite()
        || !(MIN_DIMENSION..=MAX_WIDTH).contains(&width)
        || !(MIN_DIMENSION..=MAX_HEIGHT).contains(&height)
        || !(0.0..=height).contains(&baseline)
    {
        return Err(MathError::InvalidMetrics);
    }
    Ok(MathLayout {
        svg: Arc::from(typst_svg::svg_frame(frame)),
        width,
        height,
        baseline,
    })
}

/// Syntax-level guard ensuring MiTeX output contains only math syntax and
/// allowlisted compatibility helpers (no `$` escapes or arbitrary Typst code).
fn validate_converted_math(math: &str) -> Result<(), MathError> {
    if math.is_empty() || math.contains('$') {
        return Err(MathError::Unsupported);
    }
    let root = parse_math(math);
    if !check_math_node(&root) {
        return Err(MathError::Unsupported);
    }
    Ok(())
}

fn check_math_node(node: &SyntaxNode) -> bool {
    if matches!(
        node.kind(),
        SyntaxKind::ModuleImport | SyntaxKind::ModuleInclude
    ) {
        return false;
    }
    if node.kind() == SyntaxKind::FuncCall
        && let Some(ident) = node.children().find(|c| c.kind() == SyntaxKind::Ident)
        && matches!(
            ident.text().as_str(),
            "read" | "include" | "import" | "eval" | "image" | "plugin" | "sys"
        )
    {
        return false;
    }
    let children: Vec<&SyntaxNode> = node.children().collect();
    for (i, child) in children.iter().enumerate() {
        if child.kind() == SyntaxKind::Hash {
            let next_call_ident = children
                .get(i + 1)
                .filter(|next| next.kind() == SyntaxKind::FuncCall)
                .and_then(|call| call.children().find(|c| c.kind() == SyntaxKind::Ident))
                .map(|ident| ident.text().as_str());
            if !matches!(next_call_ident, Some(name) if ALLOWED_HELPERS.contains(&name)) {
                return false;
            }
        }
        if !check_math_node(child) {
            return false;
        }
    }
    true
}

/// Measure the inline equation baseline using the zero-sized marker box placed
/// immediately before the formula, recursing into nested groups.
fn baseline_marker(frame: &Frame) -> Option<f32> {
    frame.items().find_map(|(pos, item)| {
        let y = pos.y.to_pt() as f32;
        match item {
            FrameItem::Group(group) => baseline_marker(&group.frame).map(|dy| y + dy),
            FrameItem::Shape(shape, _)
                if matches!(
                    &shape.geometry,
                    Geometry::Rect(r) if r.x.to_pt() == 0.0 && r.y.to_pt() == 0.0
                ) =>
            {
                Some(y)
            }
            _ => None,
        }
    })
}

fn missing_glyph(frame: &Frame) -> bool {
    frame.items().any(|(_, item)| match item {
        FrameItem::Text(text) => text.glyphs.iter().any(|g| g.id == 0),
        FrameItem::Group(group) => missing_glyph(&group.frame),
        _ => false,
    })
}
