use super::{line_numbers, parser};
use pulldown_cmark::{Event, Tag, TagEnd};
use std::collections::{HashMap, HashSet};

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HeadingEntry {
    pub level: u8,
    pub text: String,
    pub anchor: String,
    pub line: usize,
    pub byte_offset: usize,
}
pub fn slugify_heading_text(raw_plain: &str) -> String {
    let mut out = String::new();
    let mut sep = false;
    for ch in raw_plain.chars() {
        if ch.is_alphanumeric() {
            if sep {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
            sep = false;
        } else {
            sep = !out.is_empty();
        }
    }
    out
}
pub fn slugify_headings(md: &str) -> Vec<HeadingEntry> {
    let mut headings = Vec::new();
    let mut used = HashSet::new();
    let mut counts = HashMap::new();
    let line = line_numbers(md);
    let mut events = parser(md).into_offset_iter();
    while let Some((event, span)) = events.next() {
        let Event::Start(Tag::Heading { level, .. }) = event else {
            continue;
        };
        let mut text = String::new();
        for (part, _) in events.by_ref() {
            match part {
                Event::End(TagEnd::Heading(_)) => break,
                Event::Code(t) | Event::Text(t) | Event::InlineMath(t) | Event::DisplayMath(t) => {
                    text.push_str(&t)
                }
                Event::HardBreak | Event::SoftBreak => text.push(' '),
                _ => {}
            }
        }
        let mut base = slugify_heading_text(&text);
        if base.is_empty() {
            base.push_str("section");
        }
        let count = counts.entry(base.clone()).or_insert(0usize);
        let mut anchor = base.clone();
        while !used.insert(anchor.clone()) {
            *count += 1;
            anchor = format!("{base}-{count}");
        }
        headings.push(HeadingEntry {
            level: level as u8,
            text,
            anchor,
            line: line(span.start),
            byte_offset: span.start,
        });
    }
    headings
}
