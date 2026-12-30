//! Translate the pure reading IR once. Renderer slots retain typed payloads,
//! without serializing source paths or arbitrary Markdown into UI attributes.
mod callout;
mod checkbox;
mod code_block;
mod media_cards;
mod mermaid;
mod spoiler;
pub use media_cards::lightbox;

use super::{
    controls::*,
    icons::{LavaIcon, lava_icon},
    theme::*,
};
use crate::store::{LightboxState, ThemeStore, VaultStore, WorkspaceStore};
use lava_core::markdown::{self as md, LavaBlock as B, LavaInline as I};
use nsh_base::text_view::*;
use nsh_core::{
    element::{InContext, StyleRefinement},
    prelude::*,
};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy)]
struct RenderContext {
    vault: VaultStore,
    ws: WorkspaceStore,
    theme: ThemeStore,
    registry: Stored<Vec<CustomRenderer>>,
    images: Stored<Vec<LightboxState>>,
    notes: Stored<HashMap<String, u32>>,
}
type CustomRenderer = Rc<dyn Fn(&CustomNode) -> AnyElement>;

impl RenderContext {
    fn custom(
        self,
        name: &str,
        render: impl Fn(&CustomNode) -> AnyElement + 'static,
    ) -> CustomNode {
        let id = self.registry.with(|v| {
            v.push(Rc::new(render));
            v.len() - 1
        });
        CustomNode::new(name).with_attribute("slot", id.to_string())
    }
    fn number(self, label: &str) -> u32 {
        self.notes.with(|v| {
            let next = v.len() as u32 + 1;
            *v.entry(label.into()).or_insert(next)
        })
    }
    fn inlines(self, items: &[I]) -> Vec<Inline> {
        items
            .iter()
            .map(|i| match i {
                I::Text(t) => Inline::text(t),
                I::Strong(c) => Inline::Strong {
                    content: self.inlines(c),
                },
                I::Emphasis(c) => Inline::Emphasis {
                    content: self.inlines(c),
                },
                I::Strikethrough(c) => Inline::Strikethrough {
                    content: self.inlines(c),
                },
                I::Highlight(c) => Inline::Highlight {
                    content: self.inlines(c),
                    color: None,
                },
                I::Code(s) => Inline::Code { code: s.clone() },
                I::Math(s) => Inline::Math { tex: s.clone() },
                I::Link {
                    url,
                    title,
                    content,
                } => Inline::Link {
                    url: url.clone(),
                    title: title.clone(),
                    content: self.inlines(content),
                },
                I::Image(i) => {
                    let mut img = Image::new(&i.src);
                    img.title = i.title.clone();
                    img.alt = i.alt.clone();
                    if let Some(w) = i.width_px {
                        img.alt.push_str(&format!("|{w}"));
                    }
                    if i.centered {
                        img.alt.push_str("|center");
                    }
                    if let Some(entry) = media_cards::image_info(self, i) {
                        self.images.with(|v| v.push(entry));
                    }
                    Inline::Image(img)
                }
                I::Spoiler {
                    byte_offset,
                    content,
                } => {
                    let offset = *byte_offset;
                    let mut node = self.custom("spoiler", move |n| {
                        spoiler::pill(self, offset, n.content.clone())
                    });
                    node.content = self.inlines(content);
                    Inline::Custom(node)
                }
                I::FootnoteReference(label) => Inline::FootnoteReference {
                    label: label.clone(),
                    index: self.number(label),
                },
                I::SoftBreak => Inline::text(" "),
                I::HardBreak => Inline::Break,
            })
            .collect()
    }
    fn blocks(self, blocks: &[B]) -> Vec<Block> {
        let mut out = vec![];
        for block in blocks {
            let b = match block {
                B::Paragraph(c) => Block::paragraph(self.inlines(c)),
                B::Heading {
                    level,
                    content,
                    anchor,
                    ..
                } => Block::Heading {
                    level: *level,
                    content: self.inlines(content),
                    anchor: Some(anchor.clone()),
                    align: ColumnAlign::None,
                },
                B::Blockquote(q) => Block::Blockquote {
                    children: self.blocks(q),
                    alert: None,
                },
                B::Callout {
                    kind,
                    title,
                    fold,
                    children,
                    source_offset,
                } => {
                    let (k, f, at) = (*kind, *fold, *source_offset);
                    Block::Custom(
                        self.custom("callout", move |n| callout::card(self, n, k, f, at))
                            .with_text(title)
                            .with_children(self.blocks(children)),
                    )
                }
                B::List {
                    ordered,
                    start,
                    items,
                } => {
                    let mut plain = vec![];
                    let mut first = *start;
                    for (index, item) in items.iter().enumerate() {
                        let mut children = self.blocks(&item.content);
                        if let Some(task) = item.checkbox {
                            if !plain.is_empty() {
                                out.push(Block::List {
                                    ordered: *ordered,
                                    start: first,
                                    loose: false,
                                    items: std::mem::take(&mut plain),
                                });
                            }
                            first = start.saturating_add(index as u32 + 1);
                            if task.state == md::CheckboxState::Cancelled
                                && let Some(Block::Paragraph { content, .. }) = children.first_mut()
                            {
                                *content = vec![Inline::Strikethrough {
                                    content: std::mem::take(content),
                                }];
                            }
                            out.push(Block::Custom(
                                self.custom("task_ext", move |n| checkbox::task(self, n, task))
                                    .with_children(children),
                            ));
                        } else {
                            plain.push(ListItem::new(children));
                        }
                    }
                    if plain.is_empty() {
                        continue;
                    }
                    Block::List {
                        ordered: *ordered,
                        start: first,
                        loose: false,
                        items: plain,
                    }
                }
                B::CodeBlock {
                    language,
                    meta,
                    code,
                } => {
                    let mut b = CodeBlock::new(language.clone(), code);
                    b.meta = Some(meta.clone());
                    Block::CodeBlock(b)
                }
                B::Mermaid { source, .. } => Block::Custom(
                    self.custom("mermaid", move |n| mermaid::card(self, n.text.clone()))
                        .with_text(source),
                ),
                B::Math { tex } => Block::Math { tex: tex.clone() },
                B::Table { alignments, rows } => {
                    let mut table = Table::default();
                    table.align = alignments
                        .iter()
                        .map(|a| match a {
                            md::Alignment::None => ColumnAlign::None,
                            md::Alignment::Left => ColumnAlign::Left,
                            md::Alignment::Center => ColumnAlign::Center,
                            md::Alignment::Right => ColumnAlign::Right,
                        })
                        .collect();
                    let mut rows = rows
                        .iter()
                        .map(|r| r.iter().map(|c| TableCell::new(self.inlines(c))).collect());
                    table.head = rows.next().unwrap_or_default();
                    table.rows = rows.collect();
                    Block::Table(table)
                }
                B::Rule => Block::Rule,
                B::Audio { src, title, .. } | B::Video { src, title, .. } => {
                    let video = matches!(block, B::Video { .. });
                    let src = src.clone();
                    Block::Custom(
                        self.custom(if video { "video" } else { "audio" }, move |n| {
                            media_cards::player(self, &src, &n.text, video)
                        })
                        .with_text(title),
                    )
                }
            };
            out.push(b);
        }
        out
    }
    fn document(self, source: &md::LavaDocument) -> Document {
        let mut blocks = vec![];
        if let Some(f) = &source.frontmatter {
            let mut fields = vec![];
            if let Some(date) = &f.date {
                fields.push(format!("创建于 {date}"));
            }
            if let Some(date) = &f.last_update {
                fields.push(format!("更新于 {date}"));
            }
            fields.extend(f.tags.iter().map(|tag| format!("#{tag}")));
            fields.extend(
                f.fields
                    .iter()
                    .map(|(key, value)| format!("{key}  {value}")),
            );
            let label = if fields.is_empty() {
                f.raw.clone()
            } else {
                fields.join("   ·   ")
            };
            blocks.push(Block::Custom(
                self.custom("frontmatter", |n| {
                    text(n.text.clone())
                        .text_sm()
                        .text_color(on_surface_variant)
                        .into_element()
                })
                .with_text(label),
            ));
        }
        blocks.extend(self.blocks(&source.blocks));
        let mut doc = Document::new(blocks);
        for foot in &source.footnotes {
            let mut note = Footnote::default();
            note.label = foot.label.clone();
            note.index = self.number(&foot.label);
            note.children = self.blocks(&foot.children);
            doc.footnotes.push(note);
        }
        doc.footnotes.sort_by_key(|f| f.index);
        doc
    }
    fn nested(self, blocks: Vec<Block>) -> AnyElement {
        self.render(Document::new(blocks), false)
    }
    fn render(self, doc: Document, main: bool) -> AnyElement {
        let handle = component_ref::<TextView>();
        // TextView exposes UTF-16 ranges in its rendered plain text. Native
        // quotes/lists share a row. Custom children mount a separate TextView.
        use lava_core::{index::find_matches_in_text, text_coords::Utf16LineIndex};
        let search = self.vault.search();
        let plain = doc.plain_text();
        let index = Utf16LineIndex::new(&plain);
        let mut anchors = HashMap::new();
        let mut offset = 0;
        for block in &doc.blocks {
            if offset > 0 {
                offset += 2;
            }
            let end = offset + block.plain_text().len();
            let span = index.utf8_range_to_utf16_offsets(&plain, offset..end);
            index_headings(
                block,
                TextViewRange::new(span.start as u32, span.end as u32),
                &mut anchors,
            );
            offset = end;
        }
        if !anchors.is_empty() {
            effect(move || {
                if let Some(a) = self.ws.anchor()
                    && let Some(&range) = anchors.get(&a)
                {
                    request_animation_frame(move |_| {
                        if let Some(api) = handle.api::<TextViewApi>() {
                            api.reveal_range(range);
                        }
                    });
                }
            });
        }
        let ranges = computed(move || {
            let matches = find_matches_in_text(&plain, &search.reading_query()).unwrap_or_default();
            let ranges = matches
                .iter()
                .map(|span| {
                    let r = index.utf8_range_to_utf16_offsets(&plain, span.clone());
                    TextViewRange::new(r.start as u32, r.end as u32)
                })
                .collect::<Vec<_>>();
            (matches, ranges)
        });
        if main {
            effect(move || {
                let matches = ranges.with(|m| m.0.clone());
                spawn(async move {
                    if search.reading_find_current.get() >= matches.len() {
                        search.reading_find_current.set(0);
                    }
                    search.reading_find_matches.set(matches);
                });
            });
            effect(move || {
                let current = search.reading_find_current.get();
                if let Some(r) = ranges.with(|m| m.1.get(current).copied()) {
                    request_animation_frame(move |_| {
                        if let Some(api) = handle.api::<TextViewApi>() {
                            api.reveal_range(r)
                        }
                    });
                }
            });
        }
        nsh_base::text_view()
            .search_matches(move || ranges.with(|m| m.1.clone()))
            .current_search_match(move || main.then(|| search.reading_find_current.get() as u32))
            .component_ref(&handle)
            .document(Some(doc))
            .selectable(true)
            .styles(move || {
                let cfg = self.vault.vault_config().typography;
                styles(cfg.reading_font_size as f32, cfg.line_height)
            })
            .links(TextViewLinks::Report)
            .on_link_press(move |e: &TextViewLinkPressEvent| self.ws.open_link(&e.url))
            .render_code_block(move |b: &CodeBlock| code_block::card(self, b))
            .render_image(move |i: &InContext<Image, TextViewImageContext>| {
                media_cards::picture(self, &i.0, i.1.link.clone())
            })
            .render_custom(move |node: &CustomNode| {
                let renderer = node
                    .attributes
                    .get("slot")
                    .and_then(|s| s.parse::<usize>().ok())
                    .and_then(|i| self.registry.try_with(|v| v.get(i).cloned()).flatten());
                renderer.map_or_else(|| text(node.text.clone()).into_element(), |f| f(node))
            })
            .into_element()
    }
}

fn index_headings(block: &Block, range: TextViewRange, index: &mut HashMap<String, TextViewRange>) {
    match block {
        Block::Heading {
            anchor: Some(anchor),
            ..
        } => {
            index.insert(anchor.clone(), range);
        }
        Block::Blockquote { children, .. } => {
            for b in children {
                index_headings(b, range, index);
            }
        }
        Block::List { items, .. } => {
            for b in items.iter().flat_map(|item| &item.children) {
                index_headings(b, range, index);
            }
        }
        _ => {}
    }
}

fn styles(size: f32, line: f32) -> TextViewStyles {
    use DocHeadingTokens as H;
    let heading = |size, height| {
        Some(PartStyle(
            StyleRefinement::default()
                .text_size(px(size))
                .line_height(px(height))
                .font_weight(H::WEIGHT)
                .into(),
        ))
    };
    TextViewStyles {
        heading1: heading(H::DOC_H1_SIZE, H::DOC_H1_LINE_HEIGHT),
        heading2: heading(H::DOC_H2_SIZE, H::DOC_H2_LINE_HEIGHT),
        root: Some(PartStyle(
            StyleRefinement::default()
                .text_size(px(size))
                .line_height(px(size * line))
                .text_color(on_surface())
                .into(),
        )),
        search_match: Some(PartStyle(
            StyleRefinement::default()
                .bg(tertiary_container())
                .text_color(on_tertiary_container())
                .into(),
        )),
        current_search_match: Some(PartStyle(
            StyleRefinement::default()
                .bg(primary_container())
                .text_color(on_primary_container())
                .into(),
        )),
        highlight: Some(PartStyle(
            StyleRefinement::default()
                .bg(tertiary_container())
                .text_color(on_tertiary_container())
                .into(),
        )),
        link: Some(PartStyle(
            StyleRefinement::default()
                .text_color(primary())
                .underline()
                .into(),
        )),
        ..Default::default()
    }
}

pub fn reading_pane(vault: VaultStore, theme: ThemeStore) -> AnyElement {
    pane(vault, theme, None)
}

pub(crate) fn pane(
    vault: VaultStore,
    theme: ThemeStore,
    sync: Option<crate::features::split::ScrollSync>,
) -> AnyElement {
    let ws = vault.workspace();
    // TextView may finish reconciling previous rows after a document swap.
    // Keep the handles on the reader owner and replace only their contents.
    let cx = RenderContext {
        vault,
        ws,
        theme,
        registry: stored(vec![]),
        images: stored(vec![]),
        notes: stored(HashMap::new()),
    };
    let preview = computed(move || ws.current().map(|t| t.preview_doc));
    dynamic(move || {
        let Some(path) = ws.active_tab() else {
            return view().flex_1().into_element();
        };
        scroll()
            .test_id("reading-pane")
            .key(path.as_str().to_owned())
            .flex_1()
            .when_some(sync, |v, sync| {
                v.element_ref(&sync.preview)
                    .on_layout(move |b: &Bounds<Points>| sync.preview_layout(b.size.height.0))
                    .on_scroll(move |e: &ScrollEvent| sync.preview_scroll(e))
            })
            .child(
                view()
                    .items_center()
                    .px_4()
                    .py_5()
                    .style_when(
                        || WindowClass::current() == WindowClass::Compact,
                        |s| s.pb(px(88.)),
                    )
                    .when_some(sync, |v, sync| {
                        v.on_layout(move |b: &Bounds<Points>| sync.content_size(b.size.height.0))
                    })
                    .child(
                        view()
                            .w_full()
                            .max_w(move || {
                                px(vault.vault_config().typography.reading_max_width as f32)
                            })
                            .child(dynamic(move || {
                                let source = preview.get()?;
                                cx.registry.with(Vec::clear);
                                cx.images.with(Vec::clear);
                                cx.notes.with(HashMap::clear);
                                Some(untracked(|| cx.render(cx.document(&source), true)))
                            })),
                    ),
            )
            .into_element()
    })
}
