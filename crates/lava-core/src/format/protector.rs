use super::FormatError;
use crate::links::parser;
use pulldown_cmark::{CodeBlockKind, Event, Tag, TagEnd};
use regex::Regex;
use std::sync::LazyLock;

pub(super) static CALLOUT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t]*(?:>[ \t]*)+(\[![\w-]+\][+-]?[^\r\n]*)").ok());
static CHECKBOX: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(?:[-*+]|\d+[.)])[ \t]+(\[[-/<>!?*ni]\])(?:[ \t]|$)").ok());
static INLINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\|\|[^\r\n]+?\|\||==[^\r\n]+?==").ok());

#[derive(Clone, Copy, Debug)]
enum Kind<'a> {
    Math,
    Block,
    Callout(&'a str),
    Checkbox(bool),
    Language,
    Inline,
}

#[derive(Debug)]
struct Slot<'a> {
    kind: Kind<'a>,
    token: String,
    original: &'a str,
}

/// The restoration map borrows the exact bytes, including continuation prefixes
/// inside quoted/list math. No reconstruction from decoded parser values.
#[derive(Debug)]
pub struct SyntaxProtector<'a> {
    prefix: String,
    slots: Vec<Slot<'a>>,
}

impl<'a> SyntaxProtector<'a> {
    pub fn mask(body: &'a str) -> (String, Self) {
        let (Some(callout), Some(checkbox), Some(inline)) =
            (CALLOUT.as_ref(), CHECKBOX.as_ref(), INLINE.as_ref())
        else {
            // Protect the entire input if we cannot identify syntax safely.
            return Self::mask_spans(body, [(0..body.len(), Kind::Inline)]);
        };
        let mut spans = Vec::new();
        let mut text = Vec::new();
        let mut literal = false;
        for (event, range) in parser(body).into_offset_iter() {
            match event {
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                    literal = true;
                    // The plugin recurses into Markdown examples without asking
                    // the hook. Route those tags through our hook as well.
                    let tag = info.split([' ', ',']).next().unwrap_or_default();
                    if matches!(tag, "md" | "markdown")
                        && let Some(line) = body[range.clone()].lines().next()
                        && let Some(i) = line.find(tag)
                    {
                        let start = range.start + i;
                        spans.push((start..start + tag.len(), Kind::Language));
                    }
                }
                Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => literal = true,
                Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => literal = false,
                Event::Text(_) if !literal => text.push(range),
                Event::InlineMath(_) => spans.push((range, Kind::Math)),
                Event::DisplayMath(_) => {
                    let prefix = body[..range.start].rsplit('\n').next().unwrap_or_default();
                    let suffix = body[range.end..].split('\n').next().unwrap_or_default();
                    let block = prefix
                        .trim_matches([' ', '\t', '>', '-', '*', '+'])
                        .is_empty()
                        && suffix.trim().is_empty();
                    spans.push((range, if block { Kind::Block } else { Kind::Math }));
                }
                Event::Start(Tag::Item) => {
                    if let Some(c) = checkbox.captures(&body[range.clone()])
                        && let Some(m) = c.get(1)
                    {
                        spans.push((
                            range.start + m.start()..range.start + m.end(),
                            Kind::Checkbox(
                                !body[range.start + m.end()..range.end]
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .trim()
                                    .is_empty(),
                            ),
                        ));
                    }
                }
                _ => {}
            }
        }
        let prose = |pos| {
            text.get(text.partition_point(|r| r.end <= pos))
                .is_some_and(|r| r.contains(&pos))
        };
        for c in callout.captures_iter(body) {
            if let (Some(full), Some(m)) = (c.get(0), c.get(1))
                && prose(m.start())
            {
                spans.push((m.range(), Kind::Callout(&body[full.start()..m.start()])));
            }
        }
        for m in inline.find_iter(body) {
            if prose(m.start()) && prose(m.end() - 1) {
                spans.push((m.range(), Kind::Inline));
            }
        }
        // An outer region (e.g. a callout title containing math) owns its children.
        spans.sort_by_key(|(r, _)| r.start);
        Self::mask_spans(body, spans)
    }

    fn mask_spans(
        body: &'a str,
        spans: impl IntoIterator<Item = (std::ops::Range<usize>, Kind<'a>)>,
    ) -> (String, Self) {
        let mut nonce = String::new();
        while body.contains(&format!("LAVA{nonce}")) {
            nonce.push('Q')
        }
        let mut slots = Vec::new();
        let mut masked = String::with_capacity(body.len());
        let mut at = 0;
        for (range, kind) in spans {
            if range.start < at {
                continue;
            }
            masked.push_str(&body[at..range.start]);
            let ty = match kind {
                Kind::Math | Kind::Block => "M",
                Kind::Checkbox(_) => "CHK",
                Kind::Language => "L",
                Kind::Callout(_) => "C",
                Kind::Inline => "S",
            };
            let token = format!("LAVA{nonce}{ty}{}Z", slots.len());
            match kind {
                Kind::Checkbox(_) => masked.push_str("[x] "),
                Kind::Block => masked.push_str("<!--"),
                _ => {}
            }
            masked.push_str(&token);
            match kind {
                Kind::Block => masked.push_str("-->"),
                // A hard break survives even the paragraph-joining wrap modes.
                Kind::Callout(_) => masked.push_str("  "),
                _ => {}
            }
            at = range.end;
            slots.push(Slot {
                kind,
                token,
                original: &body[range],
            });
        }
        masked.push_str(&body[at..]);
        (
            masked,
            Self {
                prefix: format!("LAVA{nonce}"),
                slots,
            },
        )
    }

    pub(super) fn language<'b>(&'b self, tag: &'b str) -> &'b str {
        if tag.starts_with(&self.prefix)
            && let Some(slot) = self.slots.iter().find(|s| s.token == tag)
        {
            slot.original
        } else {
            tag
        }
    }

    pub fn unmask(&self, formatted: &str) -> Result<String, FormatError> {
        let mut out = String::with_capacity(formatted.len());
        let mut at = 0;
        // A single ordered scan rejects deletion, duplication and reordering.
        let mut markers = formatted.match_indices(&self.prefix);
        for (index, slot) in self.slots.iter().enumerate() {
            let fail = || {
                FormatError::ProtectionInvariantFailed(format!(
                    "第 {} 处扩展语法发生变化",
                    index + 1
                ))
            };
            let (pos, _) = markers.next().ok_or_else(fail)?;
            if pos < at || !formatted[pos..].starts_with(&slot.token) {
                return Err(fail());
            }
            let mut before = &formatted[at..pos];
            let mut end = pos + slot.token.len();
            let after = &formatted[end..];
            match slot.kind {
                Kind::Block => {
                    before = before.strip_suffix("<!--").ok_or_else(fail)?;
                    if !after.starts_with("-->") {
                        return Err(fail());
                    }
                    end += 3;
                }
                Kind::Checkbox(has_text) => {
                    before = before.strip_suffix("[x] ").ok_or_else(fail)?;
                    if has_text && after.starts_with(['\r', '\n']) {
                        // The temporary marker counts toward line width. Keep
                        // the real first word on the checkbox line.
                        end += after.len() - after.trim_start().len();
                        out.push_str(before);
                        out.push_str(slot.original);
                        out.push(' ');
                        at = end;
                        continue;
                    }
                }
                Kind::Callout(prefix) => {
                    let tail = after
                        .strip_prefix('\\')
                        .unwrap_or(after)
                        .trim_start_matches([' ', '\t']);
                    if !tail.is_empty() && !tail.starts_with(['\n', '\r']) {
                        return Err(fail());
                    }
                    end += after.len() - tail.len();
                    // The formatter compacts nested quote markers. Keep the
                    // header and its first body line in the author's style.
                    let compact = format!("{} ", ">".repeat(prefix.matches('>').count()));
                    if let Some(rest) = before.strip_suffix(&compact) {
                        out.push_str(rest);
                        out.push_str(prefix.trim_start());
                        out.push_str(slot.original);
                        if let Some((nl, line)) = tail.split_once('\n')
                            && line.starts_with(&compact)
                        {
                            out.push_str(nl);
                            out.push('\n');
                            out.push_str(prefix.trim_start());
                            end += nl.len() + 1 + compact.len();
                        }
                        at = end;
                        continue;
                    }
                }
                _ => {}
            }
            out.push_str(before);
            out.push_str(slot.original);
            at = end;
        }
        if markers.next().is_some() {
            return Err(FormatError::ProtectionInvariantFailed(
                "扩展语法标记重复".into(),
            ));
        }
        out.push_str(&formatted[at..]);
        Ok(out)
    }
}

#[test]
fn protector_regexes_compile() {
    assert!(CALLOUT.is_some());
    assert!(CHECKBOX.is_some());
    assert!(INLINE.is_some());
}
