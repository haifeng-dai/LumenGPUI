//! Direct synchronous MuPDF document wrapper used by the render worker and
//! background inspection tasks.

use super::{
    export::{extract_pages, open_pdf, remove_pages},
    navigation::{LinkRect, LinkTarget, OutlineEntry, PageLink},
    text::{PageText, TextChar, TextLine},
};
use log::debug;
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Document {
    doc: Option<mupdf::Document>,
    path: PathBuf,
    _staging: Option<tempfile::TempDir>,
    sizes: Vec<(f32, f32)>,
    outlines: Vec<OutlineEntry>,
}

impl Document {
    pub fn open_path(path: impl Into<PathBuf>) -> Result<Self, String> {
        let path = path.into();
        let (doc, staging) = open_pdf(&path).map_err(|e| format!("failed to open PDF: {e}"))?;
        let sizes = read_page_sizes(&doc)?;
        let outlines = read_outlines(&doc);
        Ok(Self {
            doc: Some(doc),
            path,
            _staging: staging,
            sizes,
            outlines,
        })
    }

    fn inner(&self) -> Result<&mupdf::Document, String> {
        self.doc
            .as_ref()
            .ok_or_else(|| "PDF document is closed".to_owned())
    }

    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }

    pub fn page_sizes(&self) -> Vec<(f32, f32)> {
        self.sizes.clone()
    }

    pub fn outline(&self) -> Vec<OutlineEntry> {
        self.outlines.clone()
    }

    pub fn delete_pages(&mut self, pages: &[u16]) -> Result<Vec<u16>, String> {
        self.delete_pages_with(pages, remove_pages, open_pdf, read_page_sizes)
    }

    fn delete_pages_with<FDel, FOpen, FSizes>(
        &mut self,
        pages: &[u16],
        remove: FDel,
        reopen: FOpen,
        read_sizes: FSizes,
    ) -> Result<Vec<u16>, String>
    where
        FDel: FnOnce(&std::path::Path, &[u16]) -> Result<Vec<u16>, String>,
        FOpen: FnOnce(
            &std::path::Path,
        ) -> Result<(mupdf::Document, Option<tempfile::TempDir>), String>,
        FSizes: FnOnce(&mupdf::Document) -> Result<Vec<(f32, f32)>, String>,
    {
        if pages.is_empty()
            || pages
                .iter()
                .any(|page| usize::from(*page) >= self.sizes.len())
        {
            return Err("Invalid page selection".into());
        }
        // Release the MuPDF file handle before atomically replacing the file
        // (required on Windows where open handles block rename/overwrite).
        self.doc = None;
        self._staging = None;
        let outcome = remove(&self.path, pages);
        match reopen(&self.path) {
            Ok((new_doc, staging)) => match read_sizes(&new_doc) {
                Ok(sizes) => {
                    let outlines = read_outlines(&new_doc);
                    self.doc = Some(new_doc);
                    self._staging = staging;
                    self.sizes = sizes;
                    self.outlines = outlines;
                }
                Err(size_err) => {
                    self.sizes.clear();
                    self.outlines.clear();
                    if outcome.is_ok() {
                        log::warn!(
                            "PDF delete_pages committed on disk but reading new page sizes failed: {size_err}"
                        );
                    } else if let Err(delete_err) = outcome {
                        return Err(format!(
                            "{delete_err}; failed to reload original document: {size_err}"
                        ));
                    }
                }
            },
            Err(reopen_err) => {
                self.sizes.clear();
                self.outlines.clear();
                if outcome.is_ok() {
                    log::warn!(
                        "PDF delete_pages committed on disk but reopening document failed: {reopen_err}"
                    );
                } else if let Err(delete_err) = outcome {
                    return Err(format!(
                        "{delete_err}; failed to reopen original document: {reopen_err}"
                    ));
                }
            }
        }
        outcome
    }

    pub fn extract_pages(&self, pages: &[u16], destination: PathBuf) -> Result<(), String> {
        if pages.is_empty()
            || pages
                .iter()
                .any(|page| usize::from(*page) >= self.sizes.len())
        {
            return Err("Invalid page selection".into());
        }
        extract_pages(&self.path, &destination, pages)
    }

    fn dimensions(&self, page: usize) -> Result<(i32, f32, f32), String> {
        let (width, height) = *self
            .sizes
            .get(page)
            .ok_or_else(|| format!("page {page} is out of range"))?;
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Err(format!("page {page} has invalid dimensions"));
        }
        Ok((
            i32::try_from(page).map_err(|_| "page number out of range".to_owned())?,
            width,
            height,
        ))
    }

    pub fn page_text(&self, page: usize) -> Result<PageText, String> {
        let (index, width, height) = self.dimensions(page)?;
        let pdf_page = self
            .inner()?
            .load_page(index)
            .map_err(|e| format!("Failed to get page: {e:?}"))?;
        let text_page = pdf_page
            .to_text_page(mupdf::TextPageFlags::empty())
            .map_err(|e| format!("Text extraction failed on page {page}: {e:?}"))?;

        struct RawChar {
            ch: char,
            x: f32,
            y: f32,
            width: f32,
            height: f32,
            font_size: f32,
            baseline: f32,
        }

        let mut groups: Vec<Vec<RawChar>> = Vec::new();
        for block in text_page.blocks() {
            if block.r#type() != mupdf::text_page::TextBlockType::Text {
                continue;
            }
            for line in block.lines() {
                for ch in line.chars() {
                    let quad = ch.quad();
                    let unicode_char = ch.char().unwrap_or(' ');
                    let origin = ch.origin();
                    let font_size = ch.size();

                    let pdf_top = origin.y - font_size * 0.75;
                    let pdf_bottom = origin.y + font_size * 0.2;
                    let left = [quad.ul.x, quad.ur.x, quad.ll.x, quad.lr.x]
                        .into_iter()
                        .fold(f32::MAX, f32::min);
                    let right = [quad.ul.x, quad.ur.x, quad.ll.x, quad.lr.x]
                        .into_iter()
                        .fold(f32::MIN, f32::max);

                    let glyph = RawChar {
                        ch: unicode_char,
                        x: left,
                        y: pdf_top,
                        width: right - left,
                        height: pdf_bottom - pdf_top,
                        font_size,
                        baseline: origin.y,
                    };

                    let same_line = groups.last().is_some_and(|group| {
                        let y = group.iter().map(|c| c.y).sum::<f32>() / group.len() as f32;
                        let h = group.iter().map(|c| c.height).sum::<f32>() / group.len() as f32;
                        let overlap = (y + h).min(glyph.y + glyph.height) - y.max(glyph.y);
                        overlap > 0.0 && overlap >= 0.3 * h.min(glyph.height)
                    });
                    if !same_line {
                        groups.push(Vec::new());
                    }
                    groups.last_mut().unwrap().push(glyph);
                }
            }
        }

        let lines: Vec<TextLine> = groups
            .into_iter()
            .map(|group| {
                let chars: Vec<TextChar> = group
                    .into_iter()
                    .map(|ch| TextChar {
                        ch: ch.ch,
                        x: ch.x,
                        y: height - ch.y - ch.height,
                        width: ch.width,
                        height: ch.height,
                        baseline: height - ch.baseline,
                        size: ch.font_size,
                    })
                    .collect();
                let x = chars.iter().map(|ch| ch.x).fold(f32::INFINITY, f32::min);
                let y = chars.iter().map(|ch| ch.y).fold(f32::INFINITY, f32::min);
                let right = chars
                    .iter()
                    .map(|ch| ch.right())
                    .fold(f32::NEG_INFINITY, f32::max);
                let top = chars
                    .iter()
                    .map(|ch| ch.top())
                    .fold(f32::NEG_INFINITY, f32::max);
                TextLine {
                    text: chars.iter().map(|ch| ch.ch).collect(),
                    baseline: chars[0].baseline,
                    chars,
                    x,
                    y,
                    width: right - x,
                    height: top - y,
                }
            })
            .collect();

        Ok(PageText {
            text: lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            lines,
            display: [1.0, 0.0, 0.0, -1.0, 0.0, height],
            page_size: (width, height),
        })
    }

    pub fn page_links(&self, page: usize) -> Result<Vec<PageLink>, String> {
        let (index, width, height) = self.dimensions(page)?;
        let doc = self.inner()?;
        let pdf_page = doc
            .load_page(index)
            .map_err(|e| format!("Failed to get page: {e:?}"))?;

        let mut links = Vec::new();
        let mut destination_bounds = HashMap::new();
        if let Ok(links_iter) = pdf_page.links() {
            for link in links_iter {
                let rect = link.bounds;
                let link_rect = LinkRect {
                    x0: rect.x0,
                    y0: rect.y0,
                    x1: rect.x1,
                    y1: rect.y1,
                };
                let view_rect = [
                    rect.x0 / width,
                    rect.y0 / height,
                    (rect.x1 - rect.x0) / width,
                    (rect.y1 - rect.y0) / height,
                ];
                let target = match link.dest {
                    Some(dest) => match usize::try_from(dest.loc.page_number) {
                        Ok(target_page) => {
                            let normalized_y = match destination_top(&dest.kind) {
                                Some(top) => {
                                    let bounds = destination_bounds
                                        .entry(target_page)
                                        .or_insert_with(|| {
                                            i32::try_from(dest.loc.page_number)
                                                .map_err(|_| "page number out of range".to_owned())
                                                .and_then(|page_no| {
                                                    doc.load_page(page_no)
                                                        .and_then(|p| p.bounds())
                                                        .map_err(|e| format!("{e:?}"))
                                                })
                                        });
                                    match bounds {
                                        Ok(bounds) => {
                                            normalized_destination_y(top, bounds.y0, bounds.y1)
                                        }
                                        Err(error) => {
                                            debug!(
                                                "PDF links: failed to read bounds for target page {target_page}: {error}"
                                            );
                                            None
                                        }
                                    }
                                }
                                None => None,
                            };
                            LinkTarget::Page {
                                page: target_page,
                                fraction: normalized_y.unwrap_or(0.0),
                            }
                        }
                        Err(_) => LinkTarget::Uri(link.uri),
                    },
                    None => LinkTarget::Uri(link.uri),
                };
                links.push(PageLink {
                    rect: link_rect,
                    view_rect,
                    target,
                });
            }
        }
        Ok(links)
    }

    #[cfg(test)]
    pub fn navigation(&self) -> Result<super::navigation::DocumentNavigation, String> {
        let links = (0..self.page_count())
            .map(|page| self.page_links(page))
            .collect::<Result<_, _>>()?;
        Ok(super::navigation::DocumentNavigation {
            links,
            outline: self.outline(),
        })
    }
}

fn read_page_sizes(doc: &mupdf::Document) -> Result<Vec<(f32, f32)>, String> {
    let page_count = doc
        .page_count()
        .map_err(|e| format!("Failed to get page count: {e:?}"))? as usize;
    let mut sizes = Vec::with_capacity(page_count);
    for i in 0..page_count {
        let size = doc
            .load_page(i as i32)
            .ok()
            .and_then(|page| page.bounds().ok())
            .map_or((612.0, 792.0), |bounds| {
                (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0)
            });
        sizes.push(size);
    }
    Ok(sizes)
}

fn read_outlines(doc: &mupdf::Document) -> Vec<OutlineEntry> {
    fn flatten(items: &[mupdf::Outline], level: usize, out: &mut Vec<OutlineEntry>) {
        for item in items {
            let page = item
                .dest
                .and_then(|dest| usize::try_from(dest.loc.page_number).ok())
                .unwrap_or(0);
            out.push(OutlineEntry {
                title: item.title.clone(),
                level,
                target: Some(LinkTarget::Page {
                    page,
                    fraction: 0.0,
                }),
            });
            flatten(&item.down, level + 1, out);
        }
    }
    let mut entries = Vec::new();
    if let Ok(outlines) = doc.outlines() {
        flatten(&outlines, 0, &mut entries);
    }
    entries
}

fn destination_top(kind: &mupdf::DestinationKind) -> Option<f32> {
    match kind {
        mupdf::DestinationKind::XYZ { top, .. }
        | mupdf::DestinationKind::FitH { top }
        | mupdf::DestinationKind::FitBH { top } => *top,
        mupdf::DestinationKind::FitR { top, .. } => Some(*top),
        mupdf::DestinationKind::Fit
        | mupdf::DestinationKind::FitV { .. }
        | mupdf::DestinationKind::FitBV { .. }
        | mupdf::DestinationKind::FitB => None,
    }
}

fn normalized_destination_y(top: f32, y0: f32, y1: f32) -> Option<f32> {
    if !top.is_finite() || !y0.is_finite() || !y1.is_finite() || y1 <= y0 {
        return None;
    }
    Some(((top - y0) / (y1 - y0)).clamp(0.0, 1.0))
}

#[cfg(test)]
mod destination_tests {
    use super::{destination_top, normalized_destination_y};

    #[test]
    fn extracts_vertical_coordinate_for_supported_kinds() {
        assert_eq!(
            destination_top(&mupdf::DestinationKind::XYZ {
                left: None,
                top: Some(25.0),
                zoom: None,
            }),
            Some(25.0)
        );
        assert_eq!(
            destination_top(&mupdf::DestinationKind::FitH { top: Some(10.0) }),
            Some(10.0)
        );
        assert_eq!(
            destination_top(&mupdf::DestinationKind::FitBH { top: Some(5.0) }),
            Some(5.0)
        );
        assert_eq!(
            destination_top(&mupdf::DestinationKind::FitR {
                left: 0.0,
                bottom: 0.0,
                right: 10.0,
                top: 50.0,
            }),
            Some(50.0)
        );
    }

    #[test]
    fn unsupported_destination_kinds_use_page_start() {
        for kind in [
            mupdf::DestinationKind::Fit,
            mupdf::DestinationKind::FitB,
            mupdf::DestinationKind::FitV { left: Some(1.0) },
            mupdf::DestinationKind::FitBV { left: Some(1.0) },
        ] {
            assert_eq!(destination_top(&kind), None);
        }
    }

    #[test]
    fn normalizes_and_clamps_coordinates_safely() {
        assert_eq!(normalized_destination_y(50.0, 0.0, 100.0), Some(0.5));
        assert_eq!(normalized_destination_y(-10.0, 0.0, 100.0), Some(0.0));
        assert_eq!(normalized_destination_y(110.0, 0.0, 100.0), Some(1.0));
        assert_eq!(normalized_destination_y(1.0, 10.0, 10.0), None);
        assert_eq!(normalized_destination_y(f32::NAN, 0.0, 1.0), None);
    }
}

#[cfg(test)]
mod delete_pages_tests {
    use super::{Document, open_pdf};

    fn two_page_pdf() -> Vec<u8> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 500] >>",
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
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

    #[test]
    fn delete_pages_reopen_failure_after_commit_reports_committed_change() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("reopen_fail.pdf");
        std::fs::write(&file, two_page_pdf()).unwrap();
        let mut doc = Document::open_path(&file).unwrap();
        assert_eq!(doc.page_count(), 2);

        let result = doc.delete_pages_with(
            &[0],
            |_, _| Ok(vec![0]),
            |_| Err("simulated reopen failure".into()),
            |_| unreachable!(),
        );
        assert_eq!(result, Ok(vec![0]));
        assert_eq!(doc.page_count(), 0);
        assert!(doc.outline().is_empty());
        assert!(doc.inner().is_err());
    }

    #[test]
    fn delete_pages_size_read_failure_after_commit_invalidates_cache() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("size_fail.pdf");
        std::fs::write(&file, two_page_pdf()).unwrap();
        let mut doc = Document::open_path(&file).unwrap();
        assert_eq!(doc.page_count(), 2);

        let result = doc.delete_pages_with(
            &[0],
            |_, _| Ok(vec![0]),
            open_pdf,
            |_| Err("simulated size read failure".into()),
        );
        assert_eq!(result, Ok(vec![0]));
        assert_eq!(doc.page_count(), 0);
        assert!(doc.outline().is_empty());
        assert!(doc.inner().is_err());
    }

    #[test]
    fn delete_pages_failure_and_reopen_failure_preserves_both_errors() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("both_fail.pdf");
        std::fs::write(&file, two_page_pdf()).unwrap();
        let mut doc = Document::open_path(&file).unwrap();

        let err = doc
            .delete_pages_with(
                &[0],
                |_, _| Err("simulated delete failure".into()),
                |_| Err("simulated reopen failure".into()),
                |_| unreachable!(),
            )
            .unwrap_err();
        assert!(err.contains("simulated delete failure"), "got: {err}");
        assert!(err.contains("simulated reopen failure"), "got: {err}");
        assert_eq!(doc.page_count(), 0);
        assert!(doc.outline().is_empty());
        assert!(doc.inner().is_err());
    }
}
