use super::{VaultPath, line_numbers, parser};
use pulldown_cmark::{Event, LinkType, Tag, TagEnd};
use std::ops::Range;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    Vault {
        path: VaultPath,
        anchor: Option<String>,
    },
    AnchorOnly(String),
    External(String),
}
impl LinkTarget {
    pub fn resolve(base: &VaultPath, url: &str) -> Option<Self> {
        if let Some(id) = url.strip_prefix('#') {
            return Some(Self::AnchorOnly(id.into()));
        }
        if url.is_empty() {
            return None;
        }
        if url.starts_with("//") || url.split(['/', '#']).next()?.contains(':') {
            return Some(Self::External(url.into()));
        }
        Some(Self::Vault {
            path: VaultPath::resolve_from(base, url).ok()?,
            anchor: url.split_once('#').map(|(_, s)| s.into()),
        })
    }
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ExtractedLink {
    pub target: LinkTarget,
    pub is_image: bool,
    pub dest_byte_range: Range<usize>,
    pub source_range: Range<usize>,
    pub line: usize,
    pub raw_dest: String,
}

// Only scan the destination of a parser-confirmed link. Delimiters, whitespace,
// titles and angle brackets are outside the returned range.
fn destination(md: &str, offset: usize, end: usize) -> Option<Range<usize>> {
    let tail = md.get(offset..end)?.trim_start();
    let angle = tail.starts_with('<');
    let start = end - tail.len() + usize::from(angle);
    let mut depth = 0;
    let mut escaped = false;
    for (i, b) in md.as_bytes()[start..end].iter().copied().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            continue;
        }
        if angle {
            if b == b'>' {
                return Some(start..start + i);
            }
        } else if b.is_ascii_whitespace() || b == b')' && depth == 0 {
            return Some(start..start + i);
        } else if b == b'(' {
            depth += 1
        } else if b == b')' {
            depth -= 1
        }
    }
    (!angle).then_some(start..end)
}

pub fn extract_links(base: &VaultPath, md: &str) -> Vec<ExtractedLink> {
    collect_links(base, md, false)
}

/// The rewriter needs one destination per definition. Backlinks instead
/// point to every visible use, retaining the definition's destination span.
pub(crate) fn extract_link_occurrences(base: &VaultPath, md: &str) -> Vec<ExtractedLink> {
    collect_links(base, md, true)
}
fn collect_links(base: &VaultPath, md: &str, occurrences: bool) -> Vec<ExtractedLink> {
    let parser = parser(md);
    let mut definitions = std::collections::HashMap::new();
    let line = line_numbers(md);
    let mut links = vec![];
    let mut record = |source_range: Range<usize>, range: Range<usize>, url: &str, is_image| {
        if let Some(target) = LinkTarget::resolve(base, url) {
            links.push(ExtractedLink {
                target,
                is_image,
                line: line(if occurrences {
                    source_range.start
                } else {
                    range.start
                }),
                raw_dest: md[range.clone()].into(),
                dest_byte_range: range,
                source_range,
            });
        }
    };
    // The parser's definition table excludes examples in fenced/indented code,
    // metadata and inline spans. It includes unused and multiline definitions.
    for (id, def) in parser.reference_definitions().iter() {
        let span = def.span.clone();
        let raw = &md[span.clone()];
        if let Some((at, _)) = raw
            .match_indices("]:")
            .find(|(i, _)| raw[..*i].bytes().rev().take_while(|&c| c == b'\\').count() % 2 == 0)
            && let Some(range) = destination(md, span.start + at + 2, span.end)
        {
            if occurrences {
                definitions.insert(id.to_lowercase(), range);
            } else {
                record(span, range, &def.dest, false);
            }
        }
    }
    let mut stack = Vec::new();
    let mut last_end = 0;
    for (event, span) in parser.into_offset_iter() {
        match event {
            Event::Start(tag @ (Tag::Link { .. } | Tag::Image { .. })) => {
                stack.push(tag);
                last_end = span.start;
                continue;
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                if let Some(tag) = stack.pop() {
                    let image = matches!(tag, Tag::Image { .. });
                    if let Tag::Link {
                        link_type,
                        dest_url,
                        id,
                        ..
                    }
                    | Tag::Image {
                        link_type,
                        dest_url,
                        id,
                        ..
                    } = tag
                    {
                        match link_type {
                            LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut
                                if occurrences =>
                            {
                                if let Some(range) = definitions.get(&id.to_lowercase()) {
                                    record(span.clone(), range.clone(), &dest_url, image);
                                }
                            }
                            LinkType::Inline => {
                                // Start after the last child, so nested images and
                                // code containing "](" cannot steal the outer edit.
                                if let Some(i) =
                                    md.get(last_end..span.end).and_then(|s| s.find("]("))
                                    && let Some(range) = destination(md, last_end + i + 2, span.end)
                                {
                                    record(span.clone(), range, &dest_url, image);
                                }
                            }
                            LinkType::Autolink => {
                                record(span.clone(), span.start + 1..span.end - 1, &dest_url, image)
                            }
                            LinkType::Email => record(
                                span.clone(),
                                span.start + 1..span.end - 1,
                                &format!("mailto:{dest_url}"),
                                image,
                            ),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        last_end = span.end;
    }
    links.sort_by_key(|l| {
        if occurrences {
            l.source_range.start
        } else {
            l.dest_byte_range.start
        }
    });
    links
}
