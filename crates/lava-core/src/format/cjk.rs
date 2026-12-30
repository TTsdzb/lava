use crate::{editor_ops::TextEdit, frontmatter::body_start, links::parser};
use pulldown_cmark::{Event, Tag, TagEnd};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

// Some markers are split across multiple Text events, so intersect source
// ranges instead of matching the decoded text of one event at a time.
static EXEMPT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\|(?:center|left|right)\b|https?://[^\s<>，。：；！？（）《》、」』|]+",
        r"|\[![\w-]+\][+-]?|\[\^[^\]\r\n]+\]|==|\|\|",
    ))
    .ok()
});
static PARTIAL_MARKER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[ \t>]*(?:(?:[-*+]|\d+[.)])[ \t]+\[[^\]]*|\[![^\]]*)$").ok());

fn cjk(c: char) -> bool {
    matches!(c,
        '\u{2e80}'..='\u{2fff}' | '\u{3040}'..='\u{312f}' | '\u{31a0}'..='\u{31bf}'
        | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{323af}'
    )
}
fn tight(a: char, b: char) -> bool {
    (cjk(a) && b.is_ascii_alphanumeric()) || (a.is_ascii_alphanumeric() && cjk(b))
}

fn punctuation(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut prev = None;
    let mut pairs = Vec::new();
    while let Some(c) = chars.next() {
        let adjacent = prev.is_some_and(cjk) || chars.peek().is_some_and(|&c| cjk(c));
        let mapped = match c {
            '(' => {
                pairs.push(adjacent);
                if adjacent { '（' } else { c }
            }
            ')' => {
                if pairs.pop().unwrap_or(adjacent) {
                    '）'
                } else {
                    c
                }
            }
            ',' if adjacent => '，',
            '?' if adjacent => '？',
            '!' if adjacent => '！',
            ';' if adjacent => '；',
            ':' if adjacent => '：',
            _ => c,
        };
        out.push(mapped);
        prev = Some(c);
    }
    out
}

fn prose_ranges(body: &str, spacing: bool) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut literal = false;
    let mut html_depth = 0usize;
    let Some(pattern) = EXEMPT.as_ref() else {
        return ranges;
    };
    let mut exempt = pattern.find_iter(body).peekable();
    let mut protected_end = 0;
    for (event, span) in parser(body).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => literal = true,
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => literal = false,
            Event::InlineHtml(tag) => {
                if tag.starts_with("</") {
                    html_depth = html_depth.saturating_sub(1)
                } else if !tag.ends_with("/>")
                    && !tag.starts_with("<!")
                    && !matches!(tag.as_ref(), "<br>" | "<hr>")
                {
                    html_depth += 1
                }
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => html_depth = 0,
            Event::Text(_) if !literal && html_depth == 0 => {
                let mut start = span.start.max(protected_end);
                while let Some(m) = exempt.next_if(|m| m.start() < span.end) {
                    // A URL starting in a link destination must not consume the
                    // text that follows the closing parenthesis.
                    if m.start() < span.start {
                        continue;
                    }
                    if start < m.start() {
                        ranges.push(start..m.start())
                    }
                    protected_end = m.end();
                    start = start.max(protected_end);
                }
                if start < span.end {
                    ranges.push(start..span.end)
                }
            }
            Event::Start(
                Tag::Link { .. }
                | Tag::Image { .. }
                | Tag::Strong
                | Tag::Emphasis
                | Tag::Strikethrough,
            )
            | Event::Code(_)
                if spacing && html_depth == 0 =>
            {
                // Only add a boundary on the prose side. Full-width punctuation
                // is deliberately outside the ideograph ranges.
                if body[..span.start].ends_with(cjk) {
                    ranges.push(span.start..span.start)
                }
                if body[span.end..].starts_with(cjk) {
                    ranges.push(span.end..span.end)
                }
            }
            _ => {}
        }
    }
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    ranges.dedup();
    ranges
}

fn process(src: &str, spacing: bool, selection: Range<usize>) -> String {
    let offset = body_start(src);
    let body = &src[offset..];
    let mut result = String::with_capacity(src.len());
    let mut at = 0;
    for span in prose_ranges(body, spacing) {
        let start = (offset + span.start).max(selection.start);
        let end = (offset + span.end).min(selection.end);
        if start > end || start < at {
            continue;
        }
        let text = &src[start..end];
        if span.is_empty() {
            if start == selection.start || end == selection.end {
                continue;
            }
            result.push_str(&src[at..start]);
            result.push(' ');
        } else if text.contains(cjk) {
            result.push_str(&src[at..start]);
            if spacing {
                result.push_str(&pangu::spacing(text))
            } else {
                result.push_str(&punctuation(text))
            }
        } else {
            continue;
        }
        at = end;
    }
    result.push_str(&src[at..]);
    result
}

pub fn format_cjk_spacing(src: &str) -> String {
    process(src, true, 0..src.len())
}
pub fn format_cjk_punctuation(src: &str) -> String {
    process(src, false, 0..src.len())
}
pub(super) fn selected(src: &str, range: Range<usize>, spacing: bool) -> String {
    process(src, spacing, range)
}

/// Check the cheap local insertion conditions before asking the Markdown parser
/// whether the boundary is prose. A paste, deletion or replacement is not typing.
pub fn live_cjk_space_edit(prev: &str, curr: &str, cursor_byte: usize) -> Option<TextEdit> {
    let added = curr.len().checked_sub(prev.len())?;
    let start = cursor_byte.checked_sub(added)?;
    let inserted = curr.get(start..cursor_byte)?;
    if !(1..=4).contains(&added)
        || inserted.chars().count() != 1
        || prev.get(..start)? != &curr[..start]
        || prev[start..] != curr[cursor_byte..]
    {
        return None;
    }
    let ch = inserted.chars().next()?;
    let pos = if curr[..start]
        .chars()
        .next_back()
        .is_some_and(|left| tight(left, ch))
    {
        start
    } else if curr[cursor_byte..]
        .chars()
        .next()
        .is_some_and(|right| tight(ch, right))
    {
        cursor_byte
    } else {
        return None;
    };
    let offset = body_start(curr);
    let body = &curr[offset..];
    let local = pos.checked_sub(offset)?;
    let line = curr[..start].rsplit('\n').next()?;
    if super::protector::CALLOUT.as_ref()?.is_match(line)
        || PARTIAL_MARKER.as_ref()?.is_match(line)
        || line
            .rsplit_once("](")
            .is_some_and(|(_, s)| !s.contains(')'))
        || line.matches('`').count() % 2 == 1
        || line
            .match_indices('$')
            .filter(|(i, _)| !line[..*i].ends_with('\\'))
            .count()
            % 2
            == 1
        || !live_prose(body, local)
    {
        return None;
    }
    Some(TextEdit {
        range: pos..pos,
        replacement: " ".into(),
    })
}

// Stop at the caret and do not allocate a list of every prose span per key.
fn live_prose(body: &str, at: usize) -> bool {
    let mut display = false;
    let mut code = false;
    for (event, span) in parser(body).into_offset_iter() {
        if span.start >= at {
            break;
        }
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_) | Tag::HtmlBlock)
                if span.contains(&at) =>
            {
                return false;
            }
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => code = false,
            Event::Text(_) if !code => {
                // While typing the closing dollars may not exist yet. Parsed
                // formulae and literal blocks never enter this branch as prose.
                if body[span.start..].starts_with("$$") && !body[..span.start].ends_with('$') {
                    display = !display
                }
                if span.contains(&at) {
                    if display {
                        return false;
                    }
                    let line = body[..at].rsplit('\n').next().unwrap_or_default();
                    let after = body[at..].split('\n').next().unwrap_or_default();
                    let start = at - line.len();
                    let Some(pattern) = EXEMPT.as_ref() else {
                        return false;
                    };
                    return !pattern
                        .find_iter(&body[start..at + after.len()])
                        .any(|m| m.range().contains(&line.len()));
                }
            }
            _ => {}
        }
    }
    false
}

#[test]
fn cjk_regexes_compile() {
    assert!(EXEMPT.is_some());
    assert!(PARTIAL_MARKER.is_some());
}
