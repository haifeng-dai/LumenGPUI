//! PDF rendering (Hayro SVG) and document inspection/editing (MuPDF) service.

pub mod hayro;
pub mod mupdf;
pub use mupdf::{RenderedPage, navigation, search, selection, service, text, worker};

pub fn export_annotated_pdf(
    source: &std::path::Path,
    destination: &std::path::Path,
    annotations: &[models::Annotation],
) -> Result<(), String> {
    mupdf::export::export_annotations_safely(source, destination, annotations)
}
