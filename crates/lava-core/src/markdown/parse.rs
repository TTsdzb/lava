use super::{LavaBlock as B, LavaInline as I, inline::inlines, *};
use crate::links::{parser, slugify_headings};
use pulldown_cmark::{CodeBlockKind, Event, Tag};
use std::{borrow::Cow, ops::Range, sync::LazyLock};
use yaml_rust2::{Yaml, YamlLoader};

pub(super) struct Node<'a> {
    pub event: Event<'a>,
    pub span: Range<usize>,
    pub children: Vec<Self>,
}

fn nodes<'a>(events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>) -> Vec<Node<'a>> {
    let mut out = vec![];
    while let Some((event, span)) = events.next() {
        if matches!(event, Event::End(_)) {
            break;
        }
        let children = if matches!(event, Event::Start(_)) {
            nodes(events)
        } else {
            vec![]
        };
        out.push(Node {
            event,
            span,
            children,
        });
    }
    out
}

fn checkbox(source: &str, span: &Range<usize>) -> Option<CheckboxNode> {
    let raw = &source[span.clone()];
    let marker = raw.trim_start_matches(|c: char| c.is_ascii_digit());
    let body = marker
        .strip_prefix(['-', '*', '+', '.', ')'])?
        .trim_start_matches([' ', '\t']);
    let bracket_byte_offset = span.end - body.len();
    let state = checkbox_at(source, bracket_byte_offset)?;
    if body
        .as_bytes()
        .get(3)
        .is_some_and(|b| !b.is_ascii_whitespace())
    {
        return None;
    }
    Some(CheckboxNode {
        state,
        bracket_byte_offset,
    })
}

// Give pulldown standard task markers *only* where it found list items.
// Replacing a single ASCII byte preserves every original source position and
// avoids interpreting [*] as emphasis or [n] as a reference.
fn normalize_tasks(md: &str) -> Cow<'_, str> {
    let mut normalized = Cow::Borrowed(md);
    for (event, span) in parser(md).into_offset_iter() {
        if matches!(event, Event::Start(Tag::Item))
            && let Some(task) = checkbox(md, &span)
            && !matches!(
                task.state,
                CheckboxState::Checked | CheckboxState::Unchecked
            )
        {
            let i = task.bracket_byte_offset + 1;
            normalized.to_mut().replace_range(i..i + 1, " ");
        }
    }
    normalized
}
pub fn parse_markdown(md: &str) -> LavaDocument {
    parse_note(&VaultPath::root(), md)
}
pub fn parse_note(path: &VaultPath, md: &str) -> LavaDocument {
    let normalized = normalize_tasks(md);
    let tree = nodes(&mut parser(&normalized).into_offset_iter());
    let mut reader = Reader {
        src: md,
        path,
        doc: LavaDocument {
            headings: slugify_headings(md),
            ..Default::default()
        },
    };
    reader.doc.blocks = reader.blocks(&tree);
    reader.doc
}
struct Reader<'a> {
    src: &'a str,
    path: &'a VaultPath,
    doc: LavaDocument,
}
impl Reader<'_> {
    fn blocks(&mut self, mut nodes: &[Node]) -> Vec<B> {
        let mut out = vec![];
        while let Some((n, rest)) = nodes.split_first() {
            let children = &n.children;
            let offset = n.span.start;
            let block = match &n.event {
                Event::Start(Tag::MetadataBlock(_)) => {
                    self.doc.frontmatter = Some(frontmatter(literal(children)));
                    nodes = rest;
                    continue;
                }
                Event::Start(Tag::FootnoteDefinition(label)) => {
                    let children = self.blocks(children);
                    self.doc.footnotes.push(LavaFootnote {
                        label: label.to_string(),
                        children,
                    });
                    nodes = rest;
                    continue;
                }
                Event::Start(Tag::Paragraph) => {
                    self.paragraph(children, &mut out);
                    nodes = rest;
                    continue;
                }
                Event::Start(Tag::Heading { level, .. }) => {
                    let content = inlines(children, self.src, true);
                    let anchor = self
                        .doc
                        .headings
                        .binary_search_by_key(&offset, |h| h.byte_offset)
                        .map(|i| self.doc.headings[i].anchor.clone())
                        .unwrap_or_default();
                    B::Heading {
                        level: *level as u8,
                        content,
                        anchor,
                        byte_offset: offset,
                    }
                }
                Event::Start(Tag::BlockQuote(_)) => {
                    if let Some((kind, title, fold)) = callout(children, self.src) {
                        let first = &children[0].children;
                        let skip = first
                            .iter()
                            .position(|n| matches!(n.event, Event::SoftBreak | Event::HardBreak))
                            .map_or(first.len(), |i| i + 1);
                        let mut body = vec![];
                        self.paragraph(&first[skip..], &mut body);
                        body.extend(self.blocks(&children[1..]));
                        B::Callout {
                            kind,
                            title,
                            fold,
                            children: body,
                            source_offset: offset,
                        }
                    } else {
                        B::Blockquote(self.blocks(children))
                    }
                }
                Event::Start(Tag::List(start)) => B::List {
                    ordered: start.is_some(),
                    start: start.unwrap_or(1).min(u32::MAX as u64) as u32,
                    items: children
                        .iter()
                        .map(|item| LavaListItem {
                            checkbox: checkbox(self.src, &item.span),
                            content: self.blocks(&item.children),
                        })
                        .collect(),
                },
                Event::Start(Tag::Table(alignments)) => B::Table {
                    alignments: alignments.clone(),
                    rows: children
                        .iter()
                        .map(|row| {
                            row.children
                                .iter()
                                .map(|cell| inlines(&cell.children, self.src, true))
                                .collect()
                        })
                        .collect(),
                },
                Event::Start(Tag::CodeBlock(info)) => {
                    let meta = match info {
                        CodeBlockKind::Fenced(s) => s.to_string(),
                        _ => String::new(),
                    };
                    let mut fields = meta.splitn(2, char::is_whitespace);
                    let language = fields.next().filter(|s| !s.is_empty()).map(str::to_owned);
                    let meta = fields.next().unwrap_or_default().trim().into();
                    let code = literal(children);
                    if language
                        .as_ref()
                        .is_some_and(|l| l.eq_ignore_ascii_case("mermaid"))
                    {
                        B::Mermaid {
                            source: code,
                            source_offset: offset,
                        }
                    } else {
                        B::CodeBlock {
                            language,
                            meta,
                            code,
                        }
                    }
                }
                Event::Rule => B::Rule,
                Event::Start(Tag::HtmlBlock) => B::Paragraph(vec![I::Text(literal(children))]),
                // Tight list paragraphs have no paragraph tag.
                _ => {
                    let count = nodes
                        .iter()
                        .take_while(|n| {
                            !matches!(
                                n.event,
                                Event::Start(
                                    Tag::Paragraph
                                        | Tag::List(_)
                                        | Tag::BlockQuote(_)
                                        | Tag::Heading { .. }
                                        | Tag::Table(_)
                                        | Tag::CodeBlock(_)
                                        | Tag::FootnoteDefinition(_)
                                        | Tag::HtmlBlock
                                ) | Event::Rule
                            )
                        })
                        .count()
                        .max(1);
                    self.paragraph(&nodes[..count], &mut out);
                    nodes = &nodes[count..];
                    continue;
                }
            };
            out.push(block);
            nodes = rest;
        }
        out
    }

    fn paragraph(&self, nodes: &[Node], out: &mut Vec<B>) {
        for chunk in nodes.split_inclusive(|n| matches!(n.event, Event::DisplayMath(_))) {
            let (body, math) = match chunk.split_last() {
                Some((
                    Node {
                        event: Event::DisplayMath(tex),
                        ..
                    },
                    body,
                )) => (body, Some(tex)),
                _ => (chunk, None),
            };
            let mut items = inlines(body, self.src, true).into_iter().peekable();
            let mut text_buf = Vec::new();
            let mut sep = None;
            while items.peek().is_some() {
                let mut line = Vec::new();
                while let Some(item) = items.next_if(|i| !matches!(i, I::SoftBreak | I::HardBreak))
                {
                    line.push(item);
                }
                if let Some(media_items) = standalone_media_line(self.path, &line) {
                    push_text_paragraph(self.path, std::mem::take(&mut text_buf), out);
                    out.push(media(self.path, &media_items).unwrap_or(B::Paragraph(media_items)));
                } else {
                    if !text_buf.is_empty()
                        && let Some(sep) = sep
                    {
                        text_buf.push(sep);
                    }
                    text_buf.extend(line);
                }
                sep = items.next();
            }
            push_text_paragraph(self.path, text_buf, out);
            if let Some(tex) = math {
                out.push(B::Math {
                    tex: tex.to_string(),
                });
            }
        }
    }
}

fn is_whitespace_only(item: &I) -> bool {
    matches!(item, I::Text(s) if s.trim().is_empty())
}

fn is_image_only_inline(item: &I) -> bool {
    match item {
        I::Image(_) => true,
        I::Link { content, .. } => {
            content.iter().any(|i| matches!(i, I::Image(_)))
                && content
                    .iter()
                    .all(|i| is_whitespace_only(i) || matches!(i, I::Image(_)))
        }
        _ => false,
    }
}

fn standalone_media_line(base: &VaultPath, line: &[I]) -> Option<Vec<I>> {
    let mut non_ws = Vec::new();
    for item in line.iter().filter(|i| !is_whitespace_only(i)) {
        if !matches!(item, I::Image(_) | I::Link { .. }) {
            return None;
        }
        non_ws.push(item.clone());
    }
    if non_ws.is_empty() {
        return None;
    }
    (media(base, &non_ws).is_some() || non_ws.iter().all(is_image_only_inline)).then_some(non_ws)
}

fn push_text_paragraph(base: &VaultPath, mut items: Vec<I>, out: &mut Vec<B>) {
    while matches!(items.first(), Some(I::SoftBreak | I::HardBreak)) {
        items.remove(0);
    }
    while matches!(items.last(), Some(I::SoftBreak | I::HardBreak)) {
        items.pop();
    }
    if items
        .iter()
        .all(|i| matches!(i, I::SoftBreak | I::HardBreak) || is_whitespace_only(i))
    {
        return;
    }
    out.push(media(base, &items).unwrap_or(B::Paragraph(items)));
}

fn media(base: &VaultPath, items: &[I]) -> Option<B> {
    let (url, title) = match items {
        [I::Image(i)] => (&i.src, i.title.clone().unwrap_or_else(|| i.alt.clone())),
        [
            I::Link {
                url,
                title,
                content,
            },
        ] => (url, title.clone().unwrap_or_else(|| I::plain_text(content))),
        _ => return None,
    };
    let extension = url
        .split(['#', '?'])
        .next()?
        .rsplit_once('.')?
        .1
        .to_ascii_lowercase();
    let resolved_path = VaultPath::resolve_from(base, url).ok();
    let src = url.clone();
    match extension.as_str() {
        "mp4" | "mov" | "mkv" | "webm" | "m4v" | "avi" => Some(B::Video {
            src,
            resolved_path,
            title,
        }),
        "m4a" | "mp3" | "wav" | "flac" | "ogg" | "opus" | "aac" => Some(B::Audio {
            src,
            resolved_path,
            title,
        }),
        _ => None,
    }
}

fn literal(nodes: &[Node]) -> String {
    nodes
        .iter()
        .filter_map(|n| match &n.event {
            Event::Text(s) | Event::Html(s) => Some(s.as_ref()),
            _ => None,
        })
        .collect()
}

static CALLOUT_HEADER: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"^\[!([a-zA-Z0-9_-]+)\]([+-])?(?:[ \t]+(.+))?$").ok());

fn callout(children: &[Node], src: &str) -> Option<(CalloutKind, String, CalloutFold)> {
    let node = children.first()?;
    if !matches!(node.event, Event::Start(Tag::Paragraph)) {
        return None;
    }
    let caps = CALLOUT_HEADER
        .as_ref()?
        .captures(src[node.span.clone()].lines().next()?.trim())?;
    use CalloutKind::*;
    let (kind, label) = match caps[1].to_ascii_lowercase().as_str() {
        "note" | "todo" => (Note, "笔记"),
        "info" => (Info, "信息"),
        "tip" | "success" | "check" | "done" | "hint" => (Tip, "提示"),
        "important" | "example" => (Important, "重要"),
        "warning" | "warn" => (Warning, "警告"),
        "danger" | "failure" | "fail" | "bug" | "error" | "missing" => (Danger, "危险"),
        "caution" => (Caution, "小心"),
        "question" | "faq" | "help" => (Question, "问题"),
        "cite" => (Cite, "引文"),
        "summary" | "abstract" | "tldr" => (Summary, "摘要"),
        "quote" => (Quote, "引用"),
        "attention" => (Attention, "注意"),
        _ => return None,
    };
    let fold = match caps.get(2).map(|m| m.as_str()) {
        Some("+") => CalloutFold::Expanded,
        Some("-") => CalloutFold::Collapsed,
        _ => CalloutFold::None,
    };
    Some((kind, caps.get(3).map_or(label, |m| m.as_str()).into(), fold))
}

fn frontmatter(raw: String) -> FrontmatterData {
    let mut data = FrontmatterData {
        raw,
        ..Default::default()
    };
    let Ok(docs) = YamlLoader::load_from_str(&data.raw) else {
        return data;
    };
    let Some(fields) = docs.first().and_then(Yaml::as_hash) else {
        return data;
    };
    for (key, yaml) in fields {
        let Some(key) = key.as_str() else { continue };
        let value = match yaml {
            Yaml::String(s) => s.clone(),
            _ => {
                let mut s = String::new();
                let _ = yaml_rust2::YamlEmitter::new(&mut s).dump(yaml);
                s.trim_start_matches("---\n").into()
            }
        };
        match key {
            "date" => data.date = Some(value),
            "last-update" | "last_update" => data.last_update = Some(value),
            "tags" => {
                data.tags = yaml.as_vec().map_or_else(
                    || value.split(',').map(|s| s.trim().into()).collect(),
                    |v| {
                        v.iter()
                            .filter_map(Yaml::as_str)
                            .map(str::to_owned)
                            .collect()
                    },
                )
            }
            _ => data.fields.push((key.into(), value)),
        }
    }
    data
}

#[test]
fn callout_header_regex_compiles() {
    assert!(CALLOUT_HEADER.is_some());
}
