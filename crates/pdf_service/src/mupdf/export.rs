//! Safe MuPDF file I/O, page deletion/extraction, and native annotation export.

use log::{error, info};
use models::{Annotation, AnnotationColor, AnnotationKind};
use std::collections::HashMap;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

// Extract via an isolated temporary file so a failed export cannot truncate an
// existing destination or the source document.
fn staging_dir() -> Result<tempfile::TempDir, String> {
    let mut root = std::env::temp_dir();
    if root.to_str().is_none() {
        #[cfg(unix)]
        {
            root = PathBuf::from("/tmp");
        }
        #[cfg(not(unix))]
        {
            root = std::env::current_dir().map_err(|e| e.to_string())?;
        }
    }
    root.to_str()
        .ok_or("No UTF-8 temporary directory for MuPDF")?;
    let mut builder = tempfile::Builder::new();
    builder.prefix("lumen-pdf-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir_in(root).map_err(|e| e.to_string())
}

// Keep the staged input alive while MuPDF can still read pages from it.
pub(crate) fn open_pdf(
    path: &Path,
) -> Result<(mupdf::Document, Option<tempfile::TempDir>), String> {
    if let Some(name) = path.to_str() {
        return mupdf::Document::open(name)
            .map(|doc| (doc, None))
            .map_err(|e| e.to_string());
    }
    let dir = staging_dir()?;
    let input = dir.path().join("input.pdf");
    let mut source = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut staged = std::fs::File::create(&input).map_err(|e| e.to_string())?;
    std::io::copy(&mut source, &mut staged).map_err(|e| e.to_string())?;
    drop(staged);
    let doc = mupdf::Document::open(input.to_str().expect("UTF-8 staging path"))
        .map_err(|e| e.to_string())?;
    Ok((doc, Some(dir)))
}

fn write_pdf(
    destination: &Path,
    write: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let parent = destination.parent().ok_or("Invalid destination")?;
    let pending = tempfile::Builder::new()
        .suffix(".pdf")
        .tempfile_in(parent)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    if let Some(name) = pending.to_str() {
        write(name)?;
    } else {
        let dir = staging_dir()?;
        let output = dir.path().join("output.pdf");
        write(output.to_str().expect("UTF-8 staging path"))?;
        std::fs::copy(output, &pending).map_err(|e| e.to_string())?;
    }
    pending.persist(destination).map_err(|e| e.to_string())
}

pub(crate) fn extract_pages(
    source: &Path,
    destination: &Path,
    pages: &[u16],
) -> Result<(), String> {
    if pages.is_empty() {
        return Err("No pages selected".into());
    }
    if same_file(source, destination) {
        return Err("The export destination is the source document".into());
    }
    write_pdf(destination, |output| {
        let (opened, _input) = open_pdf(source)?;
        let count = opened.page_count().map_err(|e| e.to_string())?;
        if pages.iter().any(|page| i32::from(*page) >= count) {
            return Err("Page out of range".into());
        }
        let mut document = mupdf::pdf::PdfDocument::try_from(opened).map_err(|e| e.to_string())?;
        let selected: std::collections::HashSet<u16> = pages.iter().copied().collect();
        for page in (0..count).rev() {
            if !selected.contains(&(page as u16)) {
                document.delete_page(page).map_err(|e| e.to_string())?;
            }
        }
        document.save(output).map_err(|e| e.to_string())?;
        Ok(())
    })
}

pub(crate) fn remove_pages(source: &Path, pages: &[u16]) -> Result<Vec<u16>, String> {
    if pages.is_empty() {
        return Err("No pages selected".into());
    }
    let mut sorted = pages.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    sorted.dedup();
    write_pdf(source, |output| {
        let (opened, _input) = open_pdf(source)?;
        let count = opened.page_count().map_err(|e| e.to_string())?;
        if sorted.iter().any(|page| i32::from(*page) >= count) {
            return Err("Page out of range".into());
        }
        if sorted.len() >= count as usize {
            return Err("Cannot delete all pages".into());
        }
        let mut document = mupdf::pdf::PdfDocument::try_from(opened).map_err(|e| e.to_string())?;
        for &page in &sorted {
            document
                .delete_page(i32::from(page))
                .map_err(|e| e.to_string())?;
        }
        document.save(output).map_err(|e| e.to_string())?;
        let expected_count = count - sorted.len() as i32;
        let (verified, _verify_staging) = open_pdf(Path::new(output))?;
        let actual_count = verified.page_count().map_err(|e| e.to_string())?;
        if actual_count != expected_count {
            return Err(format!(
                "Verified page count mismatch after deletion: expected {expected_count}, got {actual_count}"
            ));
        }
        for page in 0..actual_count {
            let loaded = verified.load_page(page).map_err(|e| e.to_string())?;
            loaded.bounds().map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    Ok(sorted)
}

pub(crate) fn export_annotations_safely(
    source: &Path,
    destination: &Path,
    annotations: &[Annotation],
) -> Result<(), String> {
    if same_file(source, destination) {
        return Err("The export destination is the source document".into());
    }
    write_pdf(destination, |output| {
        export_annotated_pdf(source, output, annotations)
    })
}

fn same_file(source: &Path, destination: &Path) -> bool {
    if source == destination {
        return true;
    }
    let (Ok(left), Ok(right)) = (std::fs::metadata(source), std::fs::metadata(destination)) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        left.dev() == right.dev() && left.ino() == right.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = (left, right);
        std::fs::canonicalize(source).ok() == std::fs::canonicalize(destination).ok()
    }
}

/// Write `annotations` as native PDF annotations into `destination` without
/// modifying `src_path`.
fn export_annotated_pdf(
    src_path: &Path,
    destination: &str,
    annotations: &[Annotation],
) -> Result<(), String> {
    let (document, _input) = open_pdf(src_path)?;
    let pdf_doc = mupdf::pdf::PdfDocument::try_from(document).map_err(|e| e.to_string())?;

    let mut by_page: HashMap<u16, Vec<&Annotation>> = HashMap::new();
    for ann in annotations {
        if ann.is_deleted {
            continue;
        }
        match &ann.kind {
            AnnotationKind::Highlight | AnnotationKind::Underline => {
                if let Some(range) = &ann.range {
                    let end = range.end_page_or();
                    for p in range.start_page..=end {
                        by_page.entry(p).or_default().push(ann);
                    }
                }
            }
            AnnotationKind::Rectangle { .. } => {
                by_page.entry(ann.page).or_default().push(ann);
            }
        }
    }

    let page_count = pdf_doc
        .page_count()
        .map_err(|e| format!("读取页数失败: {e:?}"))?;

    for (page_no, anns) in by_page {
        if page_no as i32 >= page_count {
            continue;
        }
        let mut pdf_page = match pdf_doc.load_pdf_page(page_no as i32) {
            Ok(p) => p,
            Err(e) => {
                error!("加载第 {} 页失败: {e:?}", page_no);
                continue;
            }
        };
        let bounds = match pdf_page.bounds() {
            Ok(b) => b,
            Err(_) => continue,
        };
        let page_w = bounds.x1 - bounds.x0;
        let page_h = bounds.y1 - bounds.y0;

        let char_quads = extract_page_char_quads(&pdf_page).unwrap_or_default();

        for ann in anns {
            match &ann.kind {
                AnnotationKind::Highlight | AnnotationKind::Underline => {
                    let Some(range) = &ann.range else { continue };
                    let end_page = range.end_page_or();
                    let start = if page_no == range.start_page {
                        range.start_char
                    } else {
                        0
                    };
                    let end = if page_no == end_page {
                        range.end_char
                    } else {
                        char_quads.len().saturating_sub(1)
                    };
                    if start > end || start >= char_quads.len() || end >= char_quads.len() {
                        return Err(format!(
                            "Character index out of bounds for page {page_no}: range {start}..={end}, total chars {}",
                            char_quads.len()
                        ));
                    }
                    let line_quads = merge_quads_to_lines(&char_quads[start..=end]);
                    if line_quads.is_empty() {
                        continue;
                    }
                    let annot = if matches!(ann.kind, AnnotationKind::Highlight) {
                        pdf_page.add_highlight_annotation(mupdf::pdf::AnnotationQuadPoints::new(
                            line_quads,
                        ))
                    } else {
                        pdf_page.add_underline_annotation(mupdf::pdf::AnnotationQuadPoints::new(
                            line_quads,
                        ))
                    };
                    if let Ok(mut annot) = annot {
                        let _ = apply_annotation_common(&mut annot, ann);
                        let _ = annot.update();
                    }
                }
                AnnotationKind::Rectangle { x, y, w, h } => {
                    let x0 = bounds.x0 + x * page_w;
                    let y0 = bounds.y0 + y * page_h;
                    let x1 = bounds.x0 + (x + w) * page_w;
                    let y1 = bounds.y0 + (y + h) * page_h;

                    let rect = mupdf::Rect::new(x0, y0, x1, y1);
                    if let Ok(mut annot) = pdf_page.add_rect_annotation(rect) {
                        let _ = apply_annotation_common(&mut annot, ann);
                        let _ = annot.update();
                    }
                }
            }
        }
    }

    pdf_doc.save(destination).map_err(|e| e.to_string())?;
    info!("PDF export: annotated PDF saved -> {:?}", destination);
    Ok(())
}

/// Extract per-character quads in page space in the same order as `Document::page_text`.
fn extract_page_char_quads(pdf_page: &mupdf::Page) -> Result<Vec<mupdf::Quad>, String> {
    let text_page = pdf_page
        .to_text_page(mupdf::TextPageFlags::empty())
        .map_err(|e| format!("文本提取失败: {e:?}"))?;
    let mut quads = Vec::new();
    for block in text_page.blocks() {
        if block.r#type() == mupdf::text_page::TextBlockType::Text {
            for line in block.lines() {
                for ch in line.chars() {
                    quads.push(ch.quad());
                }
            }
        }
    }
    Ok(quads)
}

/// Merge consecutive character quads on the same line into one line-spanning quad.
fn merge_quads_to_lines(quads: &[mupdf::Quad]) -> Vec<mupdf::Quad> {
    if quads.is_empty() {
        return Vec::new();
    }

    let mut lines: Vec<Vec<&mupdf::Quad>> = Vec::new();
    for q in quads {
        let y0 = q.ll.y.min(q.lr.y);
        let y1 = q.ul.y.max(q.ur.y);
        let mid = (y0 + y1) / 2.0;
        let h = (y1 - y0).abs().max(0.001);

        let mut placed = false;
        if let Some(line) = lines.last_mut() {
            let l_y0 = line
                .iter()
                .map(|lq| lq.ll.y.min(lq.lr.y))
                .fold(f32::MAX, f32::min);
            let l_y1 = line
                .iter()
                .map(|lq| lq.ul.y.max(lq.ur.y))
                .fold(f32::MIN, f32::max);
            let l_mid = (l_y0 + l_y1) / 2.0;
            let l_h = (l_y1 - l_y0).abs().max(0.001);
            if (mid - l_mid).abs() < l_h.max(h) * 0.75 {
                line.push(q);
                placed = true;
            }
        }
        if !placed {
            lines.push(vec![q]);
        }
    }

    lines
        .into_iter()
        .map(|line| {
            let mut min_x = f32::MAX;
            let mut max_x = f32::MIN;
            let mut min_y = f32::MAX;
            let mut max_y = f32::MIN;
            for q in line {
                min_x = min_x.min(q.ul.x).min(q.ur.x).min(q.ll.x).min(q.lr.x);
                max_x = max_x.max(q.ul.x).max(q.ur.x).max(q.ll.x).max(q.lr.x);
                min_y = min_y.min(q.ul.y).min(q.ur.y).min(q.ll.y).min(q.lr.y);
                max_y = max_y.max(q.ul.y).max(q.ur.y).max(q.ll.y).max(q.lr.y);
            }
            mupdf::Quad::new(
                mupdf::Point::new(min_x, min_y),
                mupdf::Point::new(max_x, min_y),
                mupdf::Point::new(min_x, max_y),
                mupdf::Point::new(max_x, max_y),
            )
        })
        .collect()
}

fn apply_annotation_common(
    annot: &mut mupdf::pdf::PdfAnnotation,
    ann: &Annotation,
) -> Result<(), String> {
    if let Some((r, g, b)) = parse_hex_color(ann.color) {
        let (red, green, blue) = match ann.kind {
            AnnotationKind::Highlight => {
                let alpha = 0.376;
                (
                    r * alpha + 1.0 * (1.0 - alpha),
                    g * alpha + 1.0 * (1.0 - alpha),
                    b * alpha + 1.0 * (1.0 - alpha),
                )
            }
            _ => (r, g, b),
        };
        annot
            .set_color(mupdf::color::AnnotationColor::Rgb { red, green, blue })
            .map_err(|e| format!("设置标注颜色失败: {e:?}"))?;
    }
    let _ = annot.set_author("Lumen");
    if let Some(note) = &ann.note
        && !note.trim().is_empty()
    {
        annot
            .set_contents(note)
            .map_err(|e| format!("设置标注笔记失败: {e:?}"))?;
    }
    Ok(())
}

fn parse_hex_color(color: AnnotationColor) -> Option<(f32, f32, f32)> {
    let hex = color.to_hex().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0))
}
