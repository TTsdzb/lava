pub mod vault_path;
pub use vault_path::{VaultPath, VaultPathError};
pub mod extractor;
pub mod rewriter;
pub mod slug;
pub use extractor::*;
pub use rewriter::*;
pub use slug::*;

pub(crate) fn parser(md: &str) -> pulldown_cmark::Parser<'_> {
    use pulldown_cmark::Options as O;
    pulldown_cmark::Parser::new_ext(
        md,
        O::ENABLE_TABLES
            | O::ENABLE_FOOTNOTES
            | O::ENABLE_STRIKETHROUGH
            | O::ENABLE_TASKLISTS
            | O::ENABLE_MATH
            | O::ENABLE_YAML_STYLE_METADATA_BLOCKS,
    )
}

fn line_numbers(md: &str) -> impl Fn(usize) -> usize {
    let breaks: Vec<_> = md.match_indices('\n').map(|(at, _)| at).collect();
    move |offset| 1 + breaks.partition_point(|&at| at < offset)
}
pub fn decode_fragment(fragment: &str) -> String {
    percent_encoding::percent_decode_str(fragment)
        .decode_utf8_lossy()
        .into_owned()
}
