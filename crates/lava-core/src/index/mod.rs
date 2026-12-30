//! In-memory vault documents, stable search order and reverse links.
mod cache;
mod search;
use crate::links::{
    ExtractedLink, HeadingEntry, LinkTarget, VaultPath, extract_link_occurrences, slugify_headings,
};
pub use cache::{VaultReconcileDiff, index_cache_path, reconcile_vault, vault_key};
pub use search::*;
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    time::SystemTime,
};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct IndexedNote {
    pub path: VaultPath,
    pub title: String,
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub size_bytes: u64,
    pub content: String,
    pub headings: Vec<HeadingEntry>,
    pub forward_links: Vec<ExtractedLink>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BacklinkHit {
    pub source_path: VaultPath,
    pub source_title: String,
    pub line: usize,
    pub byte_range: Range<usize>,
    pub snippet_before: String,
    pub link_label: String,
    pub snippet_after: String,
    pub target_anchor: Option<String>,
}
#[derive(Default, Debug)]
pub struct VaultIndex {
    notes: BTreeMap<VaultPath, IndexedNote>,
    drafts: BTreeMap<VaultPath, IndexedNote>,
    backlinks: HashMap<VaultPath, Vec<BacklinkHit>>,
}
fn plain(md: &str) -> String {
    use pulldown_cmark::Event;
    let mut result = String::new();
    for event in crate::links::parser(md) {
        match event {
            Event::Text(t) | Event::Code(t) | Event::InlineMath(t) => result.push_str(&t),
            Event::SoftBreak | Event::HardBreak => result.push(' '),
            _ => {}
        }
    }
    result.replace(['[', ']'], "")
}
fn context(s: &str) -> String {
    if !s.contains(['[', ']', '`', '*']) {
        return s.into();
    }
    let mut rendered = plain(s);
    if s.starts_with(' ') && !rendered.starts_with(' ') {
        rendered.insert(0, ' ')
    }
    if s.ends_with(' ') && !rendered.ends_with(' ') {
        rendered.push(' ')
    }
    rendered
}
impl VaultIndex {
    pub fn notes(&self) -> &BTreeMap<VaultPath, IndexedNote> {
        &self.notes
    }
    /// Drafts participate in search and reverse links, but never enter the
    /// disk cache or change the metadata used for reconciliation.
    pub fn set_draft(&mut self, path: VaultPath, content: Option<String>) {
        let Some(disk) = self.notes.get(&path) else {
            return;
        };
        let previous = self.drafts.remove(&path);
        if previous.is_none() && content.is_none() {
            return;
        }
        Self::links_remove(&mut self.backlinks, previous.as_ref().unwrap_or(disk));
        if let Some(content) = content {
            let draft = IndexedNote::parse(path.clone(), content, None);
            Self::links_add(&mut self.backlinks, &draft);
            self.drafts.insert(path, draft);
        } else {
            Self::links_add(&mut self.backlinks, disk);
        }
    }
    pub fn upsert_note(&mut self, path: VaultPath, content: String, mtime: Option<SystemTime>) {
        self.insert(IndexedNote::parse(path, content, mtime));
    }
    fn insert(&mut self, note: IndexedNote) {
        if !self.drafts.contains_key(&note.path) {
            if let Some(old) = self.notes.get(&note.path) {
                Self::links_remove(&mut self.backlinks, old);
            }
            Self::links_add(&mut self.backlinks, &note);
        }
        self.notes.insert(note.path.clone(), note);
    }
    fn links_add(backlinks: &mut HashMap<VaultPath, Vec<BacklinkHit>>, note: &IndexedNote) {
        for link in &note.forward_links {
            let LinkTarget::Vault { path, anchor } = &link.target else {
                continue;
            };
            if link.is_image || !path.is_note() {
                continue;
            }
            let range = link.source_range.clone();
            let Some(raw) = note.content.get(range.clone()) else {
                continue;
            };
            let bounds = search::excerpt(&note.content, &range);
            backlinks
                .entry(path.clone())
                .or_default()
                .push(BacklinkHit {
                    source_path: note.path.clone(),
                    source_title: note.title.clone(),
                    line: link.line,
                    snippet_before: context(&note.content[bounds.start..range.start]),
                    link_label: if range.contains(&link.dest_byte_range.start) {
                        plain(raw)
                    } else {
                        plain(raw.split_once("][").map_or(raw, |(label, _)| label))
                    },
                    snippet_after: context(&note.content[range.end..bounds.end]),
                    target_anchor: anchor.clone(),
                    byte_range: range,
                });
        }
    }
    fn links_remove(backlinks: &mut HashMap<VaultPath, Vec<BacklinkHit>>, note: &IndexedNote) {
        for link in &note.forward_links {
            if let LinkTarget::Vault { path: target, .. } = &link.target
                && let Some(hits) = backlinks.get_mut(target)
            {
                hits.retain(|h| h.source_path != note.path);
                if hits.is_empty() {
                    backlinks.remove(target);
                }
            }
        }
    }
    pub fn remove_note(&mut self, path: &VaultPath) {
        if let Some(note) = self.notes.remove(path) {
            Self::links_remove(
                &mut self.backlinks,
                &self.drafts.remove(path).unwrap_or(note),
            );
        }
    }
    pub fn backlinks_for(&self, target: &VaultPath) -> Vec<BacklinkHit> {
        let mut hits = self.backlinks.get(target).cloned().unwrap_or_default();
        hits.sort_by(|a, b| {
            a.source_path
                .cmp(&b.source_path)
                .then(a.byte_range.start.cmp(&b.byte_range.start))
        });
        hits
    }
}

impl IndexedNote {
    fn parse(path: VaultPath, content: String, mtime: Option<SystemTime>) -> Self {
        let (mtime_secs, mtime_nanos) = cache::timestamp(mtime);
        Self {
            title: path.file_name().unwrap_or_default().into(),
            size_bytes: content.len() as u64,
            forward_links: extract_link_occurrences(&path, &content),
            headings: slugify_headings(&content),
            path,
            content,
            mtime_secs,
            mtime_nanos,
        }
    }
}
