//! Markdown formatting and editor operations, entirely in UTF-8 source offsets.
mod cjk;
mod protector;
pub use cjk::{format_cjk_punctuation, format_cjk_spacing, live_cjk_space_edit};
pub use protector::SyntaxProtector;

use crate::{
    config::{DprintConfig, FormattingConfig, TextWrapMode},
    editor_ops::{TextEdit, changed_range},
    frontmatter::{body_start, newline},
    links::parser,
};
use dprint_core::configuration::NewLineKind;
use dprint_plugin_markdown::configuration::{
    ConfigurationBuilder, EmphasisKind, StrongKind, TextWrap,
};
use pulldown_cmark::{Event, Tag};
use std::ops::Range;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FormatError {
    #[error("格式化保护校验失败：{0}")]
    ProtectionInvariantFailed(String),
    #[error("Markdown 结构规范化失败：{0}")]
    Dprint(String),
}

pub trait EmbeddedCodeFormatter: Send + Sync {
    fn format_code(
        &self,
        lang: &str,
        code: &str,
        line_width: u32,
    ) -> Result<Option<String>, String>;
}
#[derive(Default, Clone, Copy, Debug)]
pub struct NoopEmbeddedCodeFormatter;
impl EmbeddedCodeFormatter for NoopEmbeddedCodeFormatter {
    fn format_code(&self, _: &str, _: &str, _: u32) -> Result<Option<String>, String> {
        Ok(None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatMode {
    Full,
    DprintOnly,
    CjkSpacing,
    CjkPunctuation,
}

fn structure(
    body: &str,
    cfg: &DprintConfig,
    nl: &str,
    embedded: &dyn EmbeddedCodeFormatter,
) -> Result<String, FormatError> {
    let config = ConfigurationBuilder::new()
        .line_width(cfg.line_width.max(1))
        .new_line_kind(if nl == "\r\n" {
            NewLineKind::CarriageReturnLineFeed
        } else {
            NewLineKind::LineFeed
        })
        .text_wrap(match cfg.text_wrap {
            TextWrapMode::Maintain => TextWrap::Maintain,
            TextWrapMode::Always => TextWrap::Always,
            TextWrapMode::Never => TextWrap::Never,
        })
        .emphasis_kind(cfg.emphasis_kind.parse().unwrap_or(EmphasisKind::Asterisks))
        .strong_kind(cfg.strong_kind.parse().unwrap_or(StrongKind::Asterisks))
        .build();
    let (masked, protector) = SyntaxProtector::mask(body);
    // The plugin silently falls back to the input on callback errors.
    let mut failure = None;
    let formatted = dprint_plugin_markdown::format_text(&masked, &config, |lang, code, width| {
        match embedded.format_code(protector.language(lang), code, width) {
            Ok(value) => Ok(value),
            Err(err) => {
                failure = Some(FormatError::Dprint(err));
                Ok(None)
            }
        }
    })
    .map_err(|e| FormatError::Dprint(e.to_string()))?;
    if let Some(err) = failure {
        return Err(err);
    }
    let mut result = protector.unmask(formatted.as_deref().unwrap_or(&masked))?;
    if !body.ends_with('\n') {
        result.truncate(result.trim_end_matches(['\r', '\n']).len())
    }
    Ok(result)
}

fn normalize_structure(
    src: &str,
    cfg: &DprintConfig,
    embedded: &dyn EmbeddedCodeFormatter,
) -> Result<String, FormatError> {
    let body = src[body_start(src)..].trim_start_matches(['\r', '\n']);
    let mut out = src[..src.len() - body.len()].to_owned();
    out.push_str(&structure(body, cfg, newline(src), embedded)?);
    Ok(out)
}

pub fn format_document(
    src: &str,
    cfg: &FormattingConfig,
    embedded: &dyn EmbeddedCodeFormatter,
) -> Result<Option<String>, FormatError> {
    format_with_mode(src, FormatMode::Full, cfg, embedded)
}

pub fn format_with_mode(
    src: &str,
    mode: FormatMode,
    cfg: &FormattingConfig,
    embedded: &dyn EmbeddedCodeFormatter,
) -> Result<Option<String>, FormatError> {
    let mut result = match mode {
        FormatMode::CjkSpacing => format_cjk_spacing(src),
        FormatMode::CjkPunctuation => format_cjk_punctuation(src),
        FormatMode::Full | FormatMode::DprintOnly => {
            normalize_structure(src, &cfg.dprint, embedded)?
        }
    };
    if mode == FormatMode::Full {
        let mut changed = false;
        for (enabled, pass) in [
            (cfg.cjk_spacing, format_cjk_spacing as fn(&str) -> String),
            (cfg.cjk_punctuation, format_cjk_punctuation),
        ] {
            if enabled {
                let next = pass(&result);
                changed |= next != result;
                result = next;
            }
        }
        // CJK edits change display widths. Reflow affected layouts once, with
        // no additional calls into the user's embedded code formatter.
        if changed && (cfg.dprint.text_wrap == TextWrapMode::Always || result.contains('|')) {
            result = normalize_structure(&result, &cfg.dprint, &NoopEmbeddedCodeFormatter)?;
        }
    }
    Ok((result != src).then_some(result))
}

pub fn format_range(
    src: &str,
    mut range: Range<usize>,
    mode: FormatMode,
    cfg: &FormattingConfig,
    embedded: &dyn EmbeddedCodeFormatter,
) -> Result<Option<TextEdit>, FormatError> {
    range.start = range.start.max(body_start(src));
    let Some(slice) = src.get(range.clone()).filter(|s| !s.trim().is_empty()) else {
        return Ok(None);
    };
    if matches!(mode, FormatMode::CjkSpacing | FormatMode::CjkPunctuation) {
        let result = cjk::selected(src, range, mode == FormatMode::CjkSpacing);
        return Ok((src != result).then(|| changed_range(src, &result)));
    }
    // A partial selection cannot be reparsed in isolation inside literal syntax.
    for (event, r) in parser(src).into_offset_iter() {
        if r.start >= range.end {
            break;
        }
        if r.end <= range.start || (range.start <= r.start && r.end <= range.end) {
            continue;
        }
        if matches!(event, Event::Start(Tag::Link { .. } | Tag::Image { .. })) {
            // Label-only selections are prose. Never parse bytes from a
            // destination or title as standalone Markdown.
            if let Some(end) = src[r.clone()].rfind("](")
                && range.end > r.start + end
            {
                return Ok(None);
            }
        }
        if matches!(
            event,
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::MetadataBlock(_))
                | Event::Code(_)
                | Event::InlineMath(_)
                | Event::DisplayMath(_)
                | Event::InlineHtml(_)
        ) {
            return Ok(None);
        }
    }
    // Keep whitespace at both splice boundaries, including the last CRLF.
    let leading = slice.len() - slice.trim_start().len();
    let core = slice.trim();
    let prefix = slice[..leading].rsplit('\n').next().unwrap_or_default();
    let indent = if core
        .lines()
        .skip(1)
        .all(|line| line.is_empty() || line.starts_with(prefix))
    {
        prefix
    } else {
        ""
    };
    let dedented = core
        .lines()
        .map(|line| line.strip_prefix(indent).unwrap_or(line))
        .collect::<Vec<_>>()
        .join(newline(src));
    let Some(formatted) = format_with_mode(&dedented, mode, cfg, embedded)? else {
        return Ok(None);
    };
    let replacement = formatted
        .lines()
        .enumerate()
        .map(|(i, line)| {
            if i == 0 || line.is_empty() {
                line.to_owned()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join(newline(src));
    if replacement == core {
        return Ok(None);
    }
    let mut edit = changed_range(core, &replacement);
    let base = range.start + leading;
    edit.range = base + edit.range.start..base + edit.range.end;
    Ok(Some(edit))
}

pub fn format_table_at(
    src: &str,
    cursor_byte: usize,
    cfg: &FormattingConfig,
) -> Result<Option<TextEdit>, FormatError> {
    let Some(range) = table_range_at(src, cursor_byte) else {
        return Ok(None);
    };
    format_range(
        src,
        range,
        FormatMode::DprintOnly,
        cfg,
        &NoopEmbeddedCodeFormatter,
    )
}
pub fn table_range_at(src: &str, cursor_byte: usize) -> Option<Range<usize>> {
    let offset = body_start(src);
    if cursor_byte < offset || !src.is_char_boundary(cursor_byte) {
        return None;
    }
    for (event, span) in parser(&src[offset..]).into_offset_iter() {
        if let Event::Start(Tag::Table(_)) = event {
            let start = offset + span.start;
            let end = start
                + src[start..offset + span.end]
                    .trim_end_matches(['\r', '\n'])
                    .len();
            if (start..=end).contains(&cursor_byte) {
                let line = src[..start].rfind('\n').map_or(0, |at| at + 1);
                let first = if src[line..start].trim().is_empty() {
                    line
                } else {
                    start
                };
                return Some(first..end);
            }
        }
    }
    None
}
