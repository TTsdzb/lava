//! Patch a single top-level scalar without round-tripping YAML.
use crate::config::FrontmatterConfig;
use chrono::Local;
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

// Match only the scalar. A trailing comment may contain arbitrary quotes.
static QUOTED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"^(?:'(?:[^']|'')*'|"(?:[^"\\]|\\.)*")"#).ok());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontmatterSpan {
    pub full_range: Range<usize>,
    pub body_range: Range<usize>,
    pub newline: &'static str,
}

pub(crate) fn newline(text: &str) -> &'static str {
    if text
        .split_once('\n')
        .is_some_and(|(line, _)| line.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    }
}

pub fn detect_frontmatter(source: &str) -> Option<FrontmatterSpan> {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let start = source.len() - text.len();
    let nl = newline(text);
    let body = text.strip_prefix("---")?.strip_prefix(nl)?;
    let first = source.len() - body.len();
    let mut at = first;
    for line in body.split_inclusive('\n') {
        let content = line
            .strip_suffix("\r\n")
            .or_else(|| line.strip_suffix('\n'))
            .unwrap_or(line);
        if content.trim_end_matches([' ', '\t']) == "---" {
            return Some(FrontmatterSpan {
                full_range: start..at + line.len(),
                body_range: first..at,
                newline: nl,
            });
        }
        at += line.len();
    }
    None
}

pub(crate) fn body_start(source: &str) -> usize {
    detect_frontmatter(source).map_or_else(
        || source.len() - source.strip_prefix('\u{feff}').unwrap_or(source).len(),
        |s| s.full_range.end,
    )
}

fn patch(source: &str, range: Range<usize>, value: &str) -> Option<String> {
    if &source[range.clone()] == value {
        return None;
    }
    let mut result = source.to_owned();
    result.replace_range(range, value);
    Some(result)
}

pub fn touch_last_update(source: &str, cfg: &FrontmatterConfig, timestamp: &str) -> Option<String> {
    let Some(span) = detect_frontmatter(source) else {
        if !cfg.add_frontmatter_to_plain_notes_on_save {
            return None;
        }
        let nl = newline(source);
        let at = body_start(source);
        return patch(
            source,
            at..at,
            &format!("---{nl}last-update: {timestamp}{nl}---{nl}{nl}"),
        );
    };
    if !cfg.auto_update_last_update_existing_only {
        return None;
    }
    let mut insert = span.body_range.end;
    let mut at = span.body_range.start;
    for line in source[span.body_range].split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        if let Some(value) = content.strip_prefix("last-update:") {
            let raw = value.trim_start();
            let start = at + content.len() - raw.len();
            // A '#' inside a quoted scalar is data, not the start of a comment.
            if let Some(m) = QUOTED.as_ref()?.find(raw) {
                return patch(source, start + 1..start + m.end() - 1, timestamp);
            }
            let end = raw
                .match_indices('#')
                .find(|(i, _)| *i == 0 || raw[..*i].ends_with(char::is_whitespace))
                .map_or(raw.len(), |(i, _)| i);
            let scalar = raw[..end].trim_end();
            if scalar.is_empty() {
                let pos = at + "last-update:".len();
                return patch(source, pos..pos, &format!(" {timestamp}"));
            }
            return patch(source, start..start + scalar.len(), timestamp);
        }
        at += line.len();
        if content.starts_with("date:") {
            insert = at
        }
    }
    patch(
        source,
        insert..insert,
        &format!("last-update: {timestamp}{}", span.newline),
    )
}

pub fn touch_last_update_now(source: &str, cfg: &FrontmatterConfig) -> Option<String> {
    touch_last_update(
        source,
        cfg,
        &Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
    )
}
pub fn force_touch_last_update(source: &str, timestamp: &str) -> Option<String> {
    touch_last_update(
        source,
        &FrontmatterConfig {
            add_frontmatter_to_plain_notes_on_save: true,
            ..Default::default()
        },
        timestamp,
    )
}
pub fn force_touch_last_update_now(source: &str) -> Option<String> {
    force_touch_last_update(
        source,
        &Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
    )
}

#[test]
fn quoted_regex_compiles() {
    assert!(QUOTED.is_some());
}
