use super::types::MathError;
use std::collections::HashSet;
use std::path::PathBuf;
use typst::foundations::Bytes;
use typst::text::Font;

#[cfg(target_os = "macos")]
const CJK_FAMILIES: &[&str] = &["PingFang SC", "Hiragino Sans GB", "Heiti SC"];

#[cfg(target_os = "windows")]
const CJK_FAMILIES: &[&str] = &["Microsoft YaHei", "SimSun"];

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const CJK_FAMILIES: &[&str] = &["Noto Sans CJK SC", "WenQuanYi Micro Hei"];

/// Load Typst's bundled math/text fonts, plus an optional host-provided override
/// via `LUMEN_MATH_FONT` (never selectable from formula content).
pub(crate) fn load_bundled_fonts() -> Result<Vec<Font>, MathError> {
    let mut fonts: Vec<Font> = typst_assets::fonts()
        .flat_map(|bytes| Font::iter(Bytes::new(bytes)))
        .collect();
    if fonts.is_empty() {
        return Err(MathError::Font("no bundled fonts available".to_owned()));
    }
    if let Some(path) = std::env::var_os("LUMEN_MATH_FONT") {
        let data = std::fs::read(&path)
            .map_err(|err| MathError::Font(format!("read LUMEN_MATH_FONT: {err}")))?;
        let extra = Font::iter(Bytes::new(data))
            .next()
            .ok_or_else(|| MathError::Font("invalid LUMEN_MATH_FONT data".to_owned()))?;
        fonts.push(extra);
    }
    Ok(fonts)
}

/// Lazily discover system CJK fallback fonts using `fontdb`, preserving TTC face
/// indices and avoiding duplicate font loads.
pub(crate) fn discover_cjk_fallback_fonts() -> Vec<Font> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    let mut seen: HashSet<(PathBuf, u32)> = HashSet::new();
    let mut loaded: Vec<Font> = Vec::new();

    for family_name in CJK_FAMILIES {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family_name)],
            ..fontdb::Query::default()
        };
        let Some(id) = db.query(&query) else {
            continue;
        };
        let Some(face) = db.face(id) else {
            continue;
        };
        let (path, index) = match &face.source {
            fontdb::Source::File(p) => (p.clone(), face.index),
            _ => continue,
        };
        if !seen.insert((path.clone(), index)) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if let Some(font) = Font::new(Bytes::new(bytes), index) {
            loaded.push(font);
            // One working CJK fallback font is sufficient for initial fallback.
            break;
        }
    }

    loaded
}
