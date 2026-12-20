use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

/// Isolated Typst compilation environment: reuses library and fonts, serves only
/// the main formula source, and denies all external file/network access.
pub(crate) struct MathWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    source: Source,
}

impl MathWorld {
    pub(crate) fn new(fonts: Vec<Font>) -> Self {
        let book = LazyHash::new(FontBook::from_fonts(&fonts));
        Self {
            library: LazyHash::new(Library::default()),
            book,
            fonts,
            source: Source::detached(""),
        }
    }

    pub(crate) fn set_source(&mut self, text: String) {
        self.source = Source::detached(text);
    }

    pub(crate) fn append_fonts(&mut self, extra: Vec<Font>) {
        if extra.is_empty() {
            return;
        }
        self.fonts.extend(extra);
        self.book = LazyHash::new(FontBook::from_fonts(&self.fonts));
    }
}

impl World for MathWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main() {
            Ok(self.source.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, _id: FileId) -> FileResult<Bytes> {
        Err(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<i64>) -> Option<Datetime> {
        None
    }
}
