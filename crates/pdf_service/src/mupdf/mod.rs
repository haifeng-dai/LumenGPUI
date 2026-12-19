//! MuPDF document inspection, text/link extraction, editing, and worker thread.
use std::sync::Arc;
pub(crate) mod export;
pub mod navigation;
pub mod search;
pub mod selection;
pub mod service;
pub mod text;
pub mod worker;

#[derive(Clone, Debug, PartialEq)]
pub struct RenderedPage {
    pub svg: Arc<String>,
    pub width: f32,
    pub height: f32,
    /// Document page count, so the view can lay out placeholders from the
    /// first page result without waiting for a separate sizes job.
    pub page_count: usize,
}

impl RenderedPage {
    pub fn byte_len(&self) -> usize {
        self.svg.len()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::navigation::LinkTarget;
    use super::*;

    /// A one-page PDF with a standard font and one drawn word. Hand-built so
    /// the test needs no fixture file and no network.
    pub(crate) fn minimal_pdf() -> Vec<u8> {
        minimal_pdf_with_rotation(0)
    }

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
    #[cfg(any(unix, windows))]
    fn edit_pdf_in_non_utf8_directory() {
        #[cfg(unix)]
        let name = {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(vec![b'p', 0xff])
        };
        #[cfg(windows)]
        let name = {
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(&[0x70, 0xd800])
        };
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(name);
        let created = std::fs::create_dir(&dir);
        // Some macOS volumes reject non-UTF-8 names at creation time.
        #[cfg(target_os = "macos")]
        if let Err(error) = &created {
            if matches!(error.raw_os_error(), Some(22 | 92)) {
                return;
            }
        }
        created.unwrap();
        let source = dir.join("source.pdf");
        let output = dir.join("output.pdf");
        let original = two_page_pdf();
        std::fs::write(&source, &original).unwrap();
        std::fs::write(&output, b"previous output").unwrap();
        let mut document = service::Document::open_path(&source).unwrap();
        let missing = dir.join("missing.pdf");
        assert!(crate::export_annotated_pdf(&missing, &output, &[]).is_err());
        assert!(document.extract_pages(&[2], output.clone()).is_err());
        assert_eq!(std::fs::read(&output).unwrap(), b"previous output");
        document.extract_pages(&[1], output.clone()).unwrap();
        assert_eq!(
            service::Document::open_path(&output).unwrap().page_count(),
            1
        );
        crate::export_annotated_pdf(&source, &output, &[]).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert_eq!(
            service::Document::open_path(&output).unwrap().page_count(),
            2
        );
        document.delete_pages(&[0]).unwrap();
        assert_eq!(document.page_sizes(), vec![(400.0, 500.0)]);
    }

    #[test]
    fn page_extraction_and_deletion_update_the_pdf() {
        let dir = std::env::temp_dir().join(format!("lumen_pdf_pages_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.pdf");
        let output = dir.join("extracted.pdf");
        let original = two_page_pdf();
        std::fs::write(&source, &original).unwrap();
        let mut document = service::Document::open_path(source.to_str().unwrap()).unwrap();
        document.extract_pages(&[1], output.clone()).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), original);
        let extracted = service::Document::open_path(output.to_str().unwrap()).unwrap();
        assert_eq!(extracted.page_sizes(), vec![(400.0, 500.0)]);
        assert!(document.extract_pages(&[0], source.clone()).is_err());
        assert_eq!(document.delete_pages(&[0]).unwrap(), vec![0]);
        assert_eq!(document.page_sizes(), vec![(400.0, 500.0)]);
        drop(extracted);
        drop(document);
        std::fs::remove_file(source).ok();
        std::fs::remove_file(output).ok();
        std::fs::remove_dir(dir).ok();
    }

    #[test]
    fn annotation_export_overwrites_only_after_a_successful_save() {
        let dir = std::env::temp_dir().join(format!("lumen_pdf_export_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.pdf");
        let output = dir.join("output.pdf");
        let original = two_page_pdf();
        std::fs::write(&source, &original).unwrap();
        std::fs::write(&output, b"previous output").unwrap();
        let annotation = models::Annotation {
            id: "rectangle".into(),
            document_id: "source".into(),
            page: 0,
            kind: models::AnnotationKind::Rectangle {
                x: 0.2,
                y: 0.2,
                w: 0.2,
                h: 0.2,
            },
            color: models::AnnotationColor::Green,
            range: None,
            note: None,
            created_at: 0,
            updated_at: 0,
            version: 1,
            is_deleted: false,
            is_dirty: false,
        };
        crate::export_annotated_pdf(&source, &output, std::slice::from_ref(&annotation)).unwrap();
        let exported = std::fs::read(&output).unwrap();
        assert_ne!(exported, original);
        let document = service::Document::open_path(output.to_str().unwrap()).unwrap();
        assert_eq!(document.page_count(), 2);
        drop(document);

        let missing = dir.join("missing.pdf");
        assert!(crate::export_annotated_pdf(&missing, &output, &[annotation]).is_err());
        assert_eq!(std::fs::read(&output).unwrap(), exported);
        assert_eq!(std::fs::read(&source).unwrap(), original);
        std::fs::remove_file(source).ok();
        std::fs::remove_file(output).ok();
        std::fs::remove_dir(dir).ok();
    }

    fn minimal_pdf_with_rotation(rotation: u16) -> Vec<u8> {
        let content = "BT /F1 24 Tf 20 150 Td (Hello MuPDF) Tj ET\n";
        let objects: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] /Rotate {rotation} /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [6 0 R] >>"),
            format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
            "<< /Type /Annot /Subtype /Link /Rect [20 140 100 170] /A << /S /URI /URI (https://example.com) >> >>".into(),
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
    fn glyphs_hit_and_highlight_on_all_page_rotations() {
        for rotation in [0, 90, 180, 270] {
            let path = std::env::temp_dir().join(format!(
                "lumen_mupdf_rotate_{}_{}.pdf",
                std::process::id(),
                rotation
            ));
            std::fs::write(&path, minimal_pdf_with_rotation(rotation)).unwrap();
            let doc = service::Document::open_path(path.to_str().unwrap()).unwrap();
            let text = doc.page_text(0).unwrap();
            let glyph = &text.lines[0].chars[0];
            let rect = text
                .display_fraction(glyph.x, glyph.y, glyph.width, glyph.height)
                .unwrap();
            assert!(rect.iter().all(|n| n.is_finite()));
            assert!(
                rect[0] >= 0.0 && rect[0] + rect[2] <= 1.01,
                "rotation {rotation}: {rect:?}"
            );
            assert!(
                rect[1] >= 0.0 && rect[1] + rect[3] <= 1.01,
                "rotation {rotation}: {rect:?}"
            );
            let (x, y) = super::selection::view_to_page(
                &text,
                (rect[0] + rect[2] / 2.0) * text.page_size.0,
                (rect[1] + rect[3] / 2.0) * text.page_size.1,
                text.page_size.0,
                text.page_size.1,
            )
            .unwrap();
            assert!(
                super::selection::hit_char(&text, x, y).is_some(),
                "rotation {rotation}"
            );
            std::fs::remove_file(path).ok();
        }
    }

    #[test]
    fn a_real_pdf_renders_and_extracts_text_with_page_boxes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("text.pdf");
        std::fs::write(&file, minimal_pdf()).unwrap();
        let path = file.to_string_lossy().to_string();

        let doc = service::Document::open_path(&path).unwrap();
        assert_eq!(doc.page_count(), 1);
        assert_eq!(doc.page_sizes(), vec![(200.0, 400.0)]);
        let navigation = doc.navigation().unwrap();
        assert_eq!(navigation.links[0].len(), 1);
        assert_eq!(
            navigation.links[0][0].target,
            LinkTarget::Uri("https://example.com".into())
        );
        let [x, y, w, h] = navigation.links[0][0].view_rect;
        assert!((x - 0.1).abs() < 0.001 && (y - 0.575).abs() < 0.001);
        assert!((w - 0.4).abs() < 0.001 && (h - 0.075).abs() < 0.001);

        let text = doc.page_text(0).unwrap();
        assert!(
            text.text.contains("Hello MuPDF"),
            "extracted: {:?}",
            text.text
        );
        assert!(!text.lines.is_empty());
        assert_eq!(text.page_size, (200.0, 400.0));
        for line in &text.lines {
            for ch in &line.chars {
                assert!(ch.x.is_finite() && ch.y.is_finite());
                assert!(ch.width >= 0.0 && ch.height >= 0.0);
            }
        }
        let range = models::TextRange {
            start_page: 0,
            start_char: 0,
            end_page: None,
            end_char: 4,
        };
        let selected = selection::selection_for_range(&text, &range, 0);
        assert_eq!(selected.text, "Hello");
        assert!(!selected.rects.is_empty());
        // Display affine must invert page-space y to the top-left view box.
        assert_eq!(text.display, [1.0, 0.0, 0.0, -1.0, 0.0, 400.0]);
    }

    #[test]
    fn outlines_and_internal_page_links_resolve_targets() {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Annots [5 0 R] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 500] >>",
            "<< /Type /Annot /Subtype /Link /Rect [10 20 110 50] /Dest [4 0 R /XYZ 0 250 null] >>",
            "<< /Type /Outlines /First 7 0 R /Last 8 0 R /Count 2 >>",
            "<< /Title (Chapter 1) /Parent 6 0 R /Next 8 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title (Chapter 2) /Parent 6 0 R /Prev 7 0 R /Dest [4 0 R /Fit] >>",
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

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nav.pdf");
        std::fs::write(&file, &pdf).unwrap();

        let doc = service::Document::open_path(&file).unwrap();
        let outline = doc.outline();
        assert_eq!(outline.len(), 2);
        assert_eq!(outline[0].title, "Chapter 1");
        assert_eq!(
            outline[0].target,
            Some(LinkTarget::Page {
                page: 0,
                fraction: 0.0,
            })
        );
        assert_eq!(outline[1].title, "Chapter 2");
        assert_eq!(
            outline[1].target,
            Some(LinkTarget::Page {
                page: 1,
                fraction: 0.0,
            })
        );

        let links = doc.page_links(0).unwrap();
        assert_eq!(links.len(), 1);
        match &links[0].target {
            LinkTarget::Page { page, fraction } => {
                assert_eq!(*page, 1);
                assert!(
                    (*fraction - 0.5).abs() < 0.01,
                    "unexpected fraction {fraction}"
                );
            }
            other => panic!("expected internal page link, got {other:?}"),
        }
    }

    #[test]
    fn delete_pages_failure_keeps_document_and_file_intact() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("two_page.pdf");
        let original = two_page_pdf();
        std::fs::write(&source, &original).unwrap();

        let mut doc = service::Document::open_path(&source).unwrap();
        assert!(doc.delete_pages(&[0, 1]).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert_eq!(doc.page_count(), 2);
        assert_eq!(doc.page_sizes(), vec![(200.0, 300.0), (400.0, 500.0)]);
        assert!(doc.page_text(0).is_ok());
    }
}
