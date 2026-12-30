//! Reading IR. Byte offsets always refer to the original UTF-8 source.
pub use pulldown_cmark::Alignment;
mod inline;
mod parse;
use crate::links::{HeadingEntry, VaultPath};
pub use crate::theme::CalloutKind;
pub use parse::{parse_markdown, parse_note};

pub trait MarkdownExtensionPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn transform_document(&self, doc: &mut LavaDocument, source: &str);
}

#[derive(Default)]
pub struct MarkdownEngine {
    plugins: Vec<Box<dyn MarkdownExtensionPlugin>>,
}
impl MarkdownEngine {
    pub fn register(&mut self, plugin: impl MarkdownExtensionPlugin + 'static) {
        self.plugins.retain(|p| p.id() != plugin.id());
        self.plugins.push(Box::new(plugin));
    }
    pub fn parse(&self, path: &VaultPath, source: &str) -> LavaDocument {
        let mut doc = parse_note(path, source);
        for p in &self.plugins {
            p.transform_document(&mut doc, source);
        }
        doc
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct LavaDocument {
    pub frontmatter: Option<FrontmatterData>,
    pub headings: Vec<HeadingEntry>,
    pub blocks: Vec<LavaBlock>,
    pub footnotes: Vec<LavaFootnote>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FrontmatterData {
    pub raw: String,
    pub date: Option<String>,
    pub last_update: Option<String>,
    pub tags: Vec<String>,
    pub fields: Vec<(String, String)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LavaFootnote {
    pub label: String,
    pub children: Vec<LavaBlock>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LavaBlock {
    Paragraph(Vec<LavaInline>),
    Heading {
        level: u8,
        content: Vec<LavaInline>,
        anchor: String,
        byte_offset: usize,
    },
    Blockquote(Vec<LavaBlock>),
    Callout {
        kind: CalloutKind,
        title: String,
        fold: CalloutFold,
        children: Vec<LavaBlock>,
        source_offset: usize,
    },
    List {
        ordered: bool,
        start: u32,
        items: Vec<LavaListItem>,
    },
    CodeBlock {
        language: Option<String>,
        meta: String,
        code: String,
    },
    Mermaid {
        source: String,
        source_offset: usize,
    },
    Math {
        tex: String,
    },
    Table {
        alignments: Vec<Alignment>,
        rows: Vec<Vec<Vec<LavaInline>>>,
    },
    Rule,
    Video {
        src: String,
        resolved_path: Option<VaultPath>,
        title: String,
    },
    Audio {
        src: String,
        resolved_path: Option<VaultPath>,
        title: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct LavaListItem {
    pub checkbox: Option<CheckboxNode>,
    pub content: Vec<LavaBlock>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckboxNode {
    pub state: CheckboxState,
    pub bracket_byte_offset: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalloutFold {
    None,
    Expanded,
    Collapsed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LavaInline {
    Text(String),
    Strong(Vec<Self>),
    Emphasis(Vec<Self>),
    Strikethrough(Vec<Self>),
    Highlight(Vec<Self>),
    Code(String),
    Math(String),
    Link {
        url: String,
        title: Option<String>,
        content: Vec<Self>,
    },
    Image(LavaImage),
    Spoiler {
        content: Vec<Self>,
        byte_offset: usize,
    },
    FootnoteReference(String),
    SoftBreak,
    HardBreak,
}
impl LavaInline {
    pub fn plain_text(items: &[Self]) -> String {
        items
            .iter()
            .map(|i| match i {
                Self::Text(t) | Self::Math(t) | Self::Code(t) | Self::FootnoteReference(t) => {
                    t.clone()
                }
                Self::Strong(c)
                | Self::Emphasis(c)
                | Self::Strikethrough(c)
                | Self::Highlight(c)
                | Self::Link { content: c, .. }
                | Self::Spoiler { content: c, .. } => Self::plain_text(c),
                Self::Image(image) => image.alt.clone(),
                Self::SoftBreak | Self::HardBreak => "\n".into(),
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LavaImage {
    pub src: String,
    pub alt: String,
    pub width_px: Option<f32>,
    pub centered: bool,
    pub title: Option<String>,
}
impl LavaImage {
    pub fn parse(src: &str, alt: &str, title: Option<String>) -> Self {
        let mut image = Self {
            src: src.into(),
            alt: alt.into(),
            width_px: None,
            centered: false,
            title,
        };
        while let Some((rest, modifier)) = image.alt.rsplit_once('|') {
            if modifier.trim().eq_ignore_ascii_case("center") {
                image.centered = true;
            } else if let Ok(n) = modifier.trim().parse::<f32>()
                && n > 0.
                && n.is_finite()
            {
                image.width_px = Some(n);
            } else {
                break;
            }
            image.alt = rest.to_owned();
        }
        image
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckboxState {
    Unchecked,
    Checked,
    InProgress,
    Cancelled,
    Forwarded,
    Scheduled,
    Important,
    Question,
    Starred,
    Note,
    Info,
}
impl CheckboxState {
    pub const ALL: [Self; 11] = [
        Self::Unchecked,
        Self::Checked,
        Self::InProgress,
        Self::Cancelled,
        Self::Forwarded,
        Self::Scheduled,
        Self::Important,
        Self::Question,
        Self::Starred,
        Self::Note,
        Self::Info,
    ];
    pub fn from_char(c: char) -> Option<Self> {
        let c = if c == 'X' { 'x' } else { c };
        Self::ALL.into_iter().find(|state| state.to_char() == c)
    }
    pub fn to_char(self) -> char {
        use CheckboxState::*;
        match self {
            Unchecked => ' ',
            Checked => 'x',
            InProgress => '/',
            Cancelled => '-',
            Forwarded => '>',
            Scheduled => '<',
            Important => '!',
            Question => '?',
            Starred => '*',
            Note => 'n',
            Info => 'i',
        }
    }
    pub fn next_primary_toggle(self) -> Self {
        if self == Self::Checked {
            Self::Unchecked
        } else {
            Self::Checked
        }
    }
}

fn checkbox_at(source: &str, at: usize) -> Option<CheckboxState> {
    let [b'[', ch, b']'] = source.as_bytes().get(at..at.checked_add(3)?)? else {
        return None;
    };
    CheckboxState::from_char(char::from(*ch))
}
pub fn toggle_checkbox_in_source(
    source: &str,
    bracket_byte_offset: usize,
    next: CheckboxState,
) -> Option<String> {
    checkbox_at(source, bracket_byte_offset)?;
    let mut out = source.to_string();
    let i = bracket_byte_offset + 1;
    out.replace_range(i..i + 1, &next.to_char().to_string());
    Some(out)
}
impl LavaDocument {
    /// Find an enclosing chain from the inside out, including nested list
    /// items. This lets the reader reveal headings inside folded callouts.
    pub fn callouts_for_heading(&self, anchor: &str) -> Vec<usize> {
        fn visit(blocks: &[LavaBlock], anchor: &str, parents: &mut Vec<usize>) -> bool {
            blocks.iter().any(|b| match b {
                LavaBlock::Heading { anchor: id, .. } => id == anchor,
                LavaBlock::Callout {
                    children,
                    source_offset,
                    ..
                } => {
                    let found = visit(children, anchor, parents);
                    if found {
                        parents.push(*source_offset);
                    }
                    found
                }
                LavaBlock::Blockquote(children) => visit(children, anchor, parents),
                LavaBlock::List { items, .. } => items
                    .iter()
                    .any(|item| visit(&item.content, anchor, parents)),
                _ => false,
            })
        }
        let mut parents = vec![];
        visit(&self.blocks, anchor, &mut parents);
        parents
    }

    pub fn callout_expanded(&self, offset: usize) -> bool {
        fn find(blocks: &[LavaBlock], at: usize) -> Option<bool> {
            blocks.iter().find_map(|b| match b {
                LavaBlock::Callout {
                    source_offset,
                    fold,
                    ..
                } if *source_offset == at => Some(*fold != CalloutFold::Collapsed),
                LavaBlock::Callout { children, .. } | LavaBlock::Blockquote(children) => {
                    find(children, at)
                }
                LavaBlock::List { items, .. } => {
                    items.iter().find_map(|item| find(&item.content, at))
                }
                _ => None,
            })
        }
        find(&self.blocks, offset)
            .or_else(|| {
                self.footnotes
                    .iter()
                    .find_map(|f| find(&f.children, offset))
            })
            .unwrap_or(false)
    }
}
