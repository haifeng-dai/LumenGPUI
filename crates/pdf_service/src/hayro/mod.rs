//! Cross-platform, read-only PDF page rendering with the hayro ecosystem.
//!
//! This is the **SVG** path, not the bitmap one: `hayro-svg` turns a page into
//! a self-contained SVG string (glyphs become `<path>` outlines, so no fonts
//! or external resources are referenced), and NSH rasterizes it with resvg.
//! That avoids bridging hayro's premultiplied `Pixmap` into NSH's straight
//! RGBA `ImageSrc::rgba`, and keeps pages sharp at any display size.
//!
//! This module covers document loading, page geometry, SVG generation, the
//! text layer, search and navigation data. `worker` adds a dedicated render
//! thread with a document/result cache on top. Nothing here touches
//! AppKit/Win32.
//!
//! Both this module and its preview view are always compiled.

use hayro_interpret::InterpreterSettings;
use hayro_svg::{RenderCache, SvgRenderSettings, convert};
use hayro_syntax::Pdf;
use std::sync::Arc;

/// A parsed PDF document. `Pdf` is `Send + Sync`, so it can live in a global
/// cache and be shared with a background render task.
pub struct HayroDocument {
    pdf: Pdf,
}

impl HayroDocument {
    /// Open a document from its bytes. Not UTF-8 path dependent (unlike
    /// MuPDF's `Document::open(&str)`), which matters on Windows and for
    /// network-mounted files.
    pub fn open(data: Vec<u8>) -> Result<Self, String> {
        Pdf::new(data)
            .map(|pdf| Self { pdf })
            .map_err(|error| format!("failed to parse PDF: {error:?}"))
    }

    /// Open a document from a path, reading it on the caller's thread.
    pub fn open_path(path: &str) -> Result<Self, String> {
        let data =
            std::fs::read(path).map_err(|error| format!("failed to read {path}: {error}"))?;
        Self::open(data)
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// Width and height in PDF points, with CropBox and page rotation applied.
    pub fn page_dimensions(&self, index: usize) -> Option<(f32, f32)> {
        self.pdf
            .pages()
            .iter()
            .nth(index)
            .map(|page| page.render_dimensions())
    }

    /// Render one page into a standalone SVG string.
    ///
    /// A fresh `RenderCache` is used per call. `RenderCache<'a>` borrows from
    /// the `Page` (its `FontCache` holds PDF data), so keeping one alive across
    /// requests would need a self-referential struct or a leak. On the SVG
    /// path the cache only holds parsed fonts/objects — the expensive part,
    /// re-reading and parsing the whole file, is handled by `worker`'s
    /// document cache instead.
    pub fn render_page_svg(&self, index: usize) -> Result<String, String> {
        let page =
            self.pdf.pages().iter().nth(index).ok_or_else(|| {
                format!("page {index} is out of range ({} pages)", self.page_count())
            })?;
        let cache = RenderCache::new();
        Ok(convert(
            page,
            &cache,
            &InterpreterSettings::default(),
            &SvgRenderSettings::default(),
        ))
    }
}

/// A rendered page: one **zoom-independent** SVG plus its natural size in PDF
/// points. Zoom is applied through the view's element box, never here.
///
/// NSH treats an SVG as `Natural::Vector`: `Want::longest` buckets the decode
/// by the *display* box (capped at `svg::MAX_SIDE`), and the platform draws the
/// shapes at device pixels, sharp at any size. Re-rendering — or even just
/// rewriting the root `width`/`height` — for a new zoom would produce a
/// different data URI, evict the parsed drawing and force a full re-parse for
/// no visual benefit.
/// Render one page of an already-open document into its zoom-independent SVG.
/// The worker owns the document and the result cache; this stays free of file
/// I/O so it can be unit-tested without fixtures.
pub(crate) fn render_page(
    document: &HayroDocument,
    page: usize,
) -> Result<crate::mupdf::RenderedPage, String> {
    let page_count = document.page_count();
    let (width, height) = document
        .page_dimensions(page)
        .ok_or_else(|| format!("page {page} is out of range ({page_count} pages)"))?;
    let svg = document.render_page_svg(page)?;
    Ok(crate::mupdf::RenderedPage {
        svg: Arc::new(svg),
        width,
        height,
        page_count,
    })
}

/// Crop a rendered page SVG to a normalized `[x, y, w, h]` region (0..=1 in
/// top-left page coordinates) by rewriting the root `<svg>` element's
/// `viewBox`, `width`, and `height`. Returns `(cropped_svg, crop_width,
/// crop_height)` in PDF points.
pub fn crop_svg(
    page_svg: &str,
    page_width: f32,
    page_height: f32,
    bbox: [f32; 4],
) -> Result<(String, f32, f32), String> {
    if !page_width.is_finite()
        || !page_height.is_finite()
        || page_width <= 0.0
        || page_height <= 0.0
    {
        return Err("Invalid page dimensions".into());
    }
    let [x, y, w, h] = bbox;
    if !bbox.iter().all(|value| value.is_finite())
        || x < 0.0
        || y < 0.0
        || w <= 0.0
        || h <= 0.0
        || x + w > 1.0001
        || y + h > 1.0001
    {
        return Err("Invalid pin geometry".into());
    }
    let cx = (x * page_width).clamp(0.0, page_width);
    let cy = (y * page_height).clamp(0.0, page_height);
    let cw = (w * page_width).min(page_width - cx);
    let ch = (h * page_height).min(page_height - cy);
    if !cw.is_finite() || !ch.is_finite() || cw <= 0.0 || ch <= 0.0 {
        return Err("Invalid pin geometry".into());
    }

    let svg_start = page_svg
        .find("<svg")
        .ok_or_else(|| "SVG missing root <svg> element".to_string())?;
    let after_name = svg_start + 4;
    let bytes = page_svg.as_bytes();
    if after_name >= bytes.len()
        || !(bytes[after_name].is_ascii_whitespace()
            || bytes[after_name] == b'>'
            || bytes[after_name] == b'/')
    {
        return Err("Malformed root <svg> element".into());
    }

    // Find the closing `>` of the opening `<svg ...>` tag, respecting quotes.
    let mut quote: Option<u8> = None;
    let mut tag_end = None;
    for (offset, &byte) in bytes[after_name..].iter().enumerate() {
        match quote {
            Some(q) if byte == q => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => {
                tag_end = Some(after_name + offset);
                break;
            }
            None => {}
        }
    }
    let tag_end = tag_end.ok_or_else(|| "Unterminated root <svg> tag".to_string())?;
    let raw_attrs = &page_svg[after_name..tag_end];
    let (raw_attrs, self_closing) = match raw_attrs.trim_end().strip_suffix('/') {
        Some(stripped) => (stripped, true),
        None => (raw_attrs, false),
    };
    let cleaned_attrs = strip_root_svg_attrs(raw_attrs, &["viewBox", "width", "height"]);

    let mut out = String::with_capacity(page_svg.len() + 64);
    out.push_str(&page_svg[..svg_start]);
    out.push_str(&format!(
        "<svg viewBox=\"{cx} {cy} {cw} {ch}\" width=\"{cw}\" height=\"{ch}\""
    ));
    out.push_str(&cleaned_attrs);
    if self_closing {
        out.push('/');
    }
    out.push_str(&page_svg[tag_end..]);
    Ok((out, cw, ch))
}

/// Remove exact-matching attribute names from an XML opening tag's attribute
/// substring, preserving all other attributes verbatim.
fn strip_root_svg_attrs(attrs: &str, remove: &[&str]) -> String {
    let bytes = attrs.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;
    while i < len {
        let ws_start = i;
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let name_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let name = &attrs[name_start..i];
        let mut j = i;
        while j < len && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < len && bytes[j] == b'=' {
            j += 1;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && (bytes[j] == b'"' || bytes[j] == b'\'') {
                let q = bytes[j];
                j += 1;
                while j < len && bytes[j] != q {
                    j += 1;
                }
                if j < len {
                    j += 1;
                }
            } else {
                while j < len && !bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
            }
            i = j;
        }
        if !remove.contains(&name) {
            out.push_str(&attrs[ws_start..i]);
        }
    }
    out
}

#[allow(dead_code)]
pub mod tests {
    #[cfg(test)]
    use super::*;

    /// Assemble a PDF from 1-based object bodies, writing a minimal xref table.
    pub fn assemble_pdf(objects: Vec<Vec<u8>>) -> Vec<u8> {
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            pdf.extend_from_slice(object);
            pdf.extend_from_slice(b"\nendobj\n");
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes(),
        );
        for offset in offsets.into_iter().skip(1) {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    /// A minimal one-page PDF: a red square plus "Hello Hayro" in a standard
    /// font. Built by hand so the tests need no fixture files, macOS, or a
    /// running NSH host.
    pub fn make_pdf(media_box: &str, rotation: u32) -> Vec<u8> {
        let content = "1 0 0 rg 20 20 100 100 re f\nBT /F1 24 Tf 20 150 Td (Hello Hayro) Tj ET\n";
        assemble_pdf(vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_vec(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox {media_box} /Rotate {rotation} /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            )
            .into_bytes(),
            format!("<< /Length {} >>\nstream\n{content}endstream", content.len()).into_bytes(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        ])
    }

    /// A one-page PDF whose only content is an 8×8 red image XObject scaled to
    /// 100×100 — a page that carries bitmaps, like a journal cover figure.
    fn make_pdf_with_image() -> Vec<u8> {
        let content = "q 100 0 0 100 50 50 cm /Im0 Do Q\n";
        let mut pixels = Vec::with_capacity(8 * 8 * 3);
        for _ in 0..64 {
            pixels.extend_from_slice(&[255, 0, 0]);
        }
        let mut image = format!(
            "<< /Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n",
            pixels.len()
        )
        .into_bytes();
        image.extend_from_slice(&pixels);
        image.extend_from_slice(b"\nendstream");
        assemble_pdf(vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /XObject << /Im0 5 0 R >> >> /Contents 4 0 R >>".to_vec(),
            format!("<< /Length {} >>\nstream\n{content}endstream", content.len()).into_bytes(),
            image,
        ])
    }

    #[test]
    fn renders_a_page_as_self_contained_glyph_paths() {
        let doc = HayroDocument::open(make_pdf("[0 0 200 200]", 0)).unwrap();
        assert_eq!(doc.page_count(), 1);
        assert_eq!(doc.page_dimensions(0), Some((200.0, 200.0)));

        let svg = doc.render_page_svg(0).unwrap();
        assert!(svg.contains("<svg"), "missing root: {svg}");
        assert!(
            svg.contains("viewBox=\"0 0 200 200\""),
            "missing viewBox: {svg}"
        );
        assert!(svg.contains("<path"), "glyphs/rect must be vector paths");
        assert!(svg.contains("<use"), "glyph runs must reuse outlines");
        // Critical for NSH: its SVG decoder draws text with system fonts and
        // only resolves inline raster data: URIs. Any of these would break.
        assert!(!svg.contains("<text"), "SVG must not depend on live text");
        assert!(!svg.contains("@font-face"), "SVG must not depend on fonts");
        // The root's `xmlns` URIs are XML namespaces, not fetched resources.
        // Only an `href` could load something external; glyph reuse must stay
        // an internal `#id` fragment.
        assert!(
            !svg.contains("href=\"http://") && !svg.contains("href=\"https://"),
            "SVG must not reference the network"
        );
        for part in svg.split("xlink:href=\"").skip(1) {
            let target = part.split('"').next().unwrap_or_default();
            assert!(target.starts_with('#'), "external SVG reference: {target}");
        }
    }

    #[test]
    fn rejects_out_of_range_pages_and_invalid_data() {
        let doc = HayroDocument::open(make_pdf("[0 0 200 200]", 0)).unwrap();
        assert!(doc.page_dimensions(1).is_none());
        assert!(doc.render_page_svg(1).is_err());
        assert!(HayroDocument::open(b"not a pdf".to_vec()).is_err());
    }

    #[test]
    fn rotated_pages_still_render_with_finite_dimensions() {
        let doc = HayroDocument::open(make_pdf("[0 0 200 100]", 90)).unwrap();
        let (width, height) = doc.page_dimensions(0).expect("page dimensions");
        assert!(width.is_finite() && width > 0.0);
        assert!(height.is_finite() && height > 0.0);
        assert!(!doc.render_page_svg(0).unwrap().is_empty());
    }

    #[test]
    fn embedded_bitmaps_become_inline_png_images() {
        let doc = HayroDocument::open(make_pdf_with_image()).unwrap();
        let svg = doc.render_page_svg(0).unwrap();
        // hayro-svg embeds bitmaps as inline PNG data URIs. Losing this would
        // silently drop every figure on a page; note the preview must show it
        // through `image()`, because NSH's `svg()` vector replay draws no
        // `<image>` at all.
        assert!(svg.contains("<image"), "{svg}");
        assert!(
            svg.contains("xlink:href=\"data:image/png;base64,"),
            "bitmap must be embedded as a PNG data URI: {svg}"
        );
    }

    #[test]
    fn render_page_is_zoom_independent_and_rejects_out_of_range() {
        let doc = HayroDocument::open(make_pdf("[0 0 200 200]", 0)).unwrap();
        let page = render_page(&doc, 0).unwrap();
        assert_eq!(page.page_count, 1);
        assert_eq!((page.width, page.height), (200.0, 200.0));
        // The markup keeps the page's natural size. Zoom is applied by the
        // element box, so this exact string must be reusable at any zoom —
        // producing a different one would invalidate NSH's parsed drawing.
        let svg = &page.svg;
        assert!(svg.contains(r#"width="200""#), "{}", svg);
        assert!(svg.contains(r#"viewBox="0 0 200 200""#), "{}", svg);
        assert_eq!(render_page(&doc, 0).unwrap(), page);
        assert!(render_page(&doc, 3).is_err());
    }

    #[test]
    fn crop_svg_rewrites_viewbox_and_dimensions_while_preserving_body() {
        let doc = HayroDocument::open(make_pdf_with_image()).unwrap();
        let page = render_page(&doc, 0).unwrap();
        let (cropped, cw, ch) =
            crop_svg(&page.svg, page.width, page.height, [0.25, 0.5, 0.5, 0.25]).unwrap();
        assert_eq!((cw, ch), (100.0, 50.0));
        assert!(cropped.contains(r#"viewBox="50 100 100 50""#), "{cropped}");
        assert!(cropped.contains(r#"width="100""#), "{cropped}");
        assert!(cropped.contains(r#"height="50""#), "{cropped}");
        assert!(!cropped.contains(r#"viewBox="0 0 200 200""#), "{cropped}");
        assert!(
            cropped.contains("xlink:href=\"data:image/png;base64,"),
            "inline images must be preserved: {cropped}"
        );
    }

    #[test]
    fn crop_svg_rejects_invalid_geometry() {
        let sample = r#"<svg viewBox="0 0 100 100" width="100" height="100"></svg>"#;
        assert!(crop_svg(sample, 100.0, 100.0, [-0.1, 0.0, 0.5, 0.5]).is_err());
        assert!(crop_svg(sample, 100.0, 100.0, [0.0, 0.0, 0.0, 0.5]).is_err());
        assert!(crop_svg(sample, 100.0, 100.0, [0.6, 0.0, 0.5, 0.5]).is_err());
        assert!(crop_svg(sample, 0.0, 100.0, [0.0, 0.0, 0.5, 0.5]).is_err());
        assert!(crop_svg("not svg", 100.0, 100.0, [0.0, 0.0, 0.5, 0.5]).is_err());
    }
}
