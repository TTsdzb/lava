use super::{LavaImage, LavaInline as I, parse::Node};
use pulldown_cmark::{Event, Tag};

pub(super) fn inlines(nodes: &[Node], src: &str, extensions: bool) -> Vec<I> {
    let mut out = vec![];
    // Open delimiters remember the output index, so their contents may include
    // other (already parsed) inline nodes. Unmatched delimiters remain literal.
    let mut open: Vec<(&str, usize, usize)> = Vec::new();
    for node in nodes {
        let nested = || inlines(&node.children, src, extensions);
        let item = match &node.event {
            Event::Text(s) if extensions => {
                let mut rest = s.as_ref();
                let mut offset = node.span.start;
                while let Some((at, marker)) = ["==", "||"]
                    .into_iter()
                    .filter_map(|m| rest.find(m).map(|i| (i, m)))
                    .min()
                {
                    if at > 0 {
                        out.push(I::Text(rest[..at].into()));
                    }
                    offset += at;
                    if !src.get(offset..).is_some_and(|s| s.starts_with(marker))
                        || src[..offset]
                            .bytes()
                            .rev()
                            .take_while(|&b| b == b'\\')
                            .count()
                            % 2
                            == 1
                    {
                        out.push(I::Text(marker.into()));
                    } else if let Some(&(m, index, start)) = open.last()
                        && m == marker
                        && out.len() > index + 1
                    {
                        let content = out.split_off(index + 1);
                        out[index] = if m == "==" {
                            I::Highlight(content)
                        } else {
                            I::Spoiler {
                                content,
                                byte_offset: start,
                            }
                        };
                        open.pop();
                    } else {
                        open.push((marker, out.len(), offset));
                        out.push(I::Text(marker.into()));
                    }
                    rest = &rest[at + 2..];
                    offset += 2;
                }
                if !rest.is_empty() {
                    out.push(I::Text(rest.into()));
                }
                continue;
            }
            Event::Text(s) => I::Text(s.to_string()),
            Event::Code(s) => I::Code(s.to_string()),
            Event::InlineMath(s) | Event::DisplayMath(s) => I::Math(s.to_string()),
            Event::FootnoteReference(s) => I::FootnoteReference(s.to_string()),
            Event::SoftBreak => {
                open.clear();
                I::SoftBreak
            }
            Event::HardBreak => {
                open.clear();
                I::HardBreak
            }
            Event::Start(Tag::Strong) => I::Strong(nested()),
            Event::Start(Tag::Emphasis) => I::Emphasis(nested()),
            Event::Start(Tag::Strikethrough) => I::Strikethrough(nested()),
            Event::Start(Tag::Link {
                dest_url, title, ..
            }) => I::Link {
                url: dest_url.to_string(),
                title: (!title.is_empty()).then(|| title.to_string()),
                content: inlines(&node.children, src, false),
            },
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => I::Image(LavaImage::parse(
                dest_url,
                &I::plain_text(&inlines(&node.children, src, false)),
                (!title.is_empty()).then(|| title.to_string()),
            )),
            _ => continue,
        };
        out.push(item);
    }
    out
}
