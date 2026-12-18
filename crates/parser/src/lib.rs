pub mod abbreviation;
mod bibtex;
pub mod export;
pub mod metadata;
pub mod normalize;
pub mod subscription;
pub mod text;
pub mod time;

pub use abbreviation::abbreviate_journal_name;
pub use metadata::ArxivParser;
pub use metadata::BibTeXParser;
pub use metadata::DblpParser;
pub use metadata::DoiParser;
pub use metadata::OpenAlexParser;
pub use metadata::institutional_author_flags;
pub use subscription::ElsevierSubscriptionParser;
pub use subscription::IeeeSubscriptionParser;
pub use subscription::NatureSubscriptionParser;
pub use text::format_author_names;

use anyhow::Result;
use models::Literature;

pub const USER_AGENT: &str = "Lumen/0.1 (mailto:haifeng_dai@seu.edu.cn)";

#[allow(async_fn_in_trait)]
pub trait MetadataParser: Send + Sync {
    async fn parse(&self, input: &str) -> Result<Vec<Literature>>;
}
