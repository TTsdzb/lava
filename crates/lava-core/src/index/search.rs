use super::{VaultIndex, VaultPath};
use aho_corasick::{AhoCorasick, AhoCorasickBuilder};
use memchr::{memchr, memchr_iter, memrchr};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    pub pattern: String,
    pub case_sensitive: bool,
    pub use_regex: bool,
    pub dir_prefix: Option<VaultPath>,
    pub max_matches_per_note: usize,
}
impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            case_sensitive: false,
            use_regex: false,
            dir_prefix: None,
            max_matches_per_note: 100,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub line: usize,
    pub byte_range: Range<usize>,
    pub snippet: String,
    pub snippet_match_range: Range<usize>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSearchGroup {
    pub path: VaultPath,
    pub title: String,
    pub parent_dir: VaultPath,
    pub hits: Vec<SearchHit>,
}
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct SearchResponse {
    pub groups: Vec<NoteSearchGroup>,
    pub total_notes: usize,
    pub total_matches: usize,
}
#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error("正则表达式无效 · {0}")]
    InvalidRegex(String),
    #[error("无法搜索 · {0}")]
    InvalidPattern(#[from] aho_corasick::BuildError),
}

enum Matcher {
    Empty,
    Plain(AhoCorasick),
    Regex(regex::Regex),
}
impl Matcher {
    fn new(q: &SearchQuery) -> Result<Self, SearchError> {
        let pattern = &q.pattern;
        if pattern.is_empty() {
            return Ok(Self::Empty);
        }
        // Unicode folding can change byte lengths. Match the escaped literal
        // against the original text to retain the exact source coordinates.
        if q.use_regex
            || (!q.case_sensitive
                && pattern
                    .chars()
                    .any(|c| !c.is_ascii() && (c.is_lowercase() || c.is_uppercase())))
        {
            let expr = if q.use_regex {
                pattern.clone()
            } else {
                regex::escape(pattern)
            };
            return regex::RegexBuilder::new(&expr)
                .case_insensitive(!q.case_sensitive)
                .build()
                .map(Self::Regex)
                .map_err(|e| SearchError::InvalidRegex(e.to_string()));
        }
        Ok(Self::Plain(
            AhoCorasickBuilder::new()
                .ascii_case_insensitive(!q.case_sensitive)
                .build([pattern])?,
        ))
    }
    fn ranges<'a>(&'a self, text: &'a str) -> Box<dyn Iterator<Item = Range<usize>> + 'a> {
        match self {
            Self::Empty => Box::new(std::iter::empty()),
            Self::Plain(ac) => Box::new(ac.find_iter(text).map(|m| m.range())),
            Self::Regex(re) => Box::new(re.find_iter(text).map(|m| m.range())),
        }
    }
}
pub fn find_matches_in_text(
    text: &str,
    query: &SearchQuery,
) -> Result<Vec<Range<usize>>, SearchError> {
    Ok(Matcher::new(query)?.ranges(text).collect())
}
pub(super) fn excerpt(text: &str, range: &Range<usize>) -> Range<usize> {
    let bytes = text.as_bytes();
    let left = text.ceil_char_boundary(range.start.saturating_sub(120));
    let right = text.floor_char_boundary((range.end + 160).min(text.len()));
    let start = memrchr(b'\n', &bytes[left..range.start]).map_or(left, |i| left + i + 1);
    let end = memchr(b'\n', &bytes[range.end..right]).map_or(right, |i| range.end + i);
    start..end
}
impl VaultIndex {
    pub fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let matcher = Matcher::new(query)?;
        let mut response = SearchResponse::default();
        for note in self.notes.values() {
            let note = self.drafts.get(&note.path).unwrap_or(note);
            let path = &note.path;
            if let Some(dir) = &query.dir_prefix
                && path != dir
                && !path
                    .as_str()
                    .strip_prefix(dir.as_str().trim_end_matches('/'))
                    .is_some_and(|tail| tail.starts_with('/'))
            {
                continue;
            }
            let mut hits = vec![];
            let (mut line, mut previous) = (1, 0);
            for span in matcher
                .ranges(&note.content)
                .take(query.max_matches_per_note)
            {
                line += memchr_iter(b'\n', &note.content.as_bytes()[previous..span.start]).count();
                previous = span.start;
                let bounds = excerpt(&note.content, &span);
                hits.push(SearchHit {
                    line,
                    snippet_match_range: span.start - bounds.start..span.end - bounds.start,
                    snippet: note.content[bounds].into(),
                    byte_range: span,
                });
            }
            if !hits.is_empty() {
                response.total_matches += hits.len();
                response.groups.push(NoteSearchGroup {
                    path: path.clone(),
                    title: note.title.clone(),
                    parent_dir: path.parent().unwrap_or_else(VaultPath::root),
                    hits,
                });
            }
        }
        response.total_notes = response.groups.len();
        Ok(response)
    }
}
