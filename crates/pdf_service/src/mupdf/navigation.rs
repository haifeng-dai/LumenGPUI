//! Navigation structures (links, outline) for PDF documents.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// Where a link or an outline item goes.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    /// A page of this document. `fraction` is measured **down from the top**,
    /// 0..1 — exactly what `PaneNav::goto` takes, and independent of zoom.
    Page { page: usize, fraction: f32 },
    /// An external URL (`/S /URI`).
    Uri(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageLink {
    pub rect: LinkRect,
    /// Normalised `[left, top, width, height]` with the origin at the page's
    /// **top left**. Multiply by the laid-out box to place a hit region at any
    /// zoom.
    pub view_rect: [f32; 4],
    pub target: LinkTarget,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineEntry {
    pub title: String,
    pub level: usize,
    pub target: Option<LinkTarget>,
}

/// Everything needed to make the document navigable, in one cheap read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocumentNavigation {
    /// One list per page, in document order.
    pub links: Vec<Vec<PageLink>>,
    /// The outline tree, flattened depth-first; `level` restores the nesting.
    pub outline: Vec<OutlineEntry>,
}
