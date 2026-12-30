//! One ordered update stream per vault. The watcher owns no UI handles and
//! sends only paths. Searches read the same index on the blocking pool.
use super::{VaultStore, workspace_store::PreparedNote};
use futures_channel::mpsc::{self, UnboundedSender};
use futures_util::StreamExt;
use lava_core::{
    config::VaultConfig,
    index::{BacklinkHit, SearchQuery, SearchResponse, VaultIndex},
    links::{HeadingEntry, VaultPath},
    vault::{ConflictInfo, IgnoreRules, VaultFsBatch, VaultWatcher, scan_vault_tree},
};
use nsh_core::prelude::*;
use std::{
    collections::HashMap,
    ops::Range,
    rc::Rc,
    sync::{Arc, RwLock},
};

#[derive(Clone, PartialEq, Debug)]
pub enum ConflictTarget {
    SyncthingConflict(ConflictInfo),
    DirtyBuffer {
        path: VaultPath,
        unsaved: String,
        disk: String,
    },
}

enum Update {
    Batch(VaultFsBatch),
    Saved(VaultPath),
    Draft(VaultPath, Option<String>),
}
type Headings = HashMap<VaultPath, Vec<HeadingEntry>>;
fn headings(index: &VaultIndex) -> Headings {
    index
        .notes()
        .iter()
        .map(|(p, n)| (p.clone(), n.headings.clone()))
        .collect()
}

#[derive(Clone, Copy)]
pub struct SearchStore {
    index: Stored<Arc<RwLock<VaultIndex>>>,
    watcher: Stored<Option<VaultWatcher>>,
    updates: Stored<Option<UnboundedSender<Update>>>,
    session: Stored<u64>,
    revision: Signal<u64>,
    pub index_ready: Signal<bool>,
    pub indexing: Signal<bool>,
    pub query: Signal<String>,
    pub case_sensitive: Signal<bool>,
    pub use_regex: Signal<bool>,
    pub dir_filter: Signal<String>,
    pub results: Signal<Option<Rc<SearchResponse>>>,
    pub regex_error: Signal<Option<String>>,
    pub searching: Signal<bool>,
    pub active_match: Signal<usize>,
    query_gen: Stored<u64>,
    pub reading_find_open: Signal<bool>,
    pub reading_find_query: Signal<String>,
    pub reading_find_matches: Signal<Vec<Range<usize>>>,
    pub reading_find_current: Signal<usize>,
    pub reading_options: Signal<(bool, bool)>,
    pub backlinks: Signal<Vec<BacklinkHit>>,
    pub conflict: Signal<Option<ConflictTarget>>,
    pub pending: Signal<Vec<ConflictTarget>>,
}
impl SearchStore {
    pub(super) fn new() -> Self {
        Self {
            index: stored(Arc::default()),
            watcher: stored(None),
            updates: stored(None),
            session: stored(0),
            revision: signal(0),
            index_ready: signal(false),
            indexing: signal(false),
            query: signal(String::new()),
            case_sensitive: signal(false),
            use_regex: signal(false),
            dir_filter: signal(String::new()),
            results: signal(None),
            regex_error: signal(None),
            searching: signal(false),
            active_match: signal(0),
            query_gen: stored(0),
            reading_find_open: signal(false),
            reading_find_query: signal(String::new()),
            reading_find_matches: signal(vec![]),
            reading_find_current: signal(0),
            reading_options: signal((false, false)),
            backlinks: signal(vec![]),
            conflict: signal(None),
            pending: signal(vec![]),
        }
    }
    pub fn reading_query(self) -> SearchQuery {
        let (case_sensitive, use_regex) = self.reading_options.get();
        SearchQuery {
            pattern: self.reading_find_query.get(),
            case_sensitive,
            use_regex,
            ..Default::default()
        }
    }
    pub fn show_find(self, q: SearchQuery, at: usize) {
        self.reading_options.set((q.case_sensitive, q.use_regex));
        self.reading_find_query.set(q.pattern);
        self.reading_find_current.set(at);
        self.reading_find_open.set(true);
    }
    pub fn close_find(self) {
        self.reading_find_open.set(false);
        self.reading_find_query.set(String::new());
        self.reading_find_matches.set(vec![]);
        self.reading_find_current.set(0);
    }
    pub fn search_query(self) -> Result<SearchQuery, String> {
        let dir = self.dir_filter.get();
        let dir_prefix = if dir.trim().is_empty() {
            None
        } else {
            Some(VaultPath::from_vault_root(dir.trim()).map_err(|_| "目录无效".to_owned())?)
        };
        Ok(SearchQuery {
            pattern: self.query.get(),
            case_sensitive: self.case_sensitive.get(),
            use_regex: self.use_regex.get(),
            dir_prefix,
            ..Default::default()
        })
    }
    pub(super) fn bind(self, vault: VaultStore) {
        effect(move || {
            self.revision.get();
            let generation = self.query_gen.with(|v| {
                *v += 1;
                *v
            });
            let query = self.search_query();
            let ready = self.index_ready.get();
            let index = self.index.get();
            spawn(async move {
                if self.query_gen.try_with(|g| *g) != Some(generation) {
                    return;
                }
                self.results.set(None);
                self.regex_error.set(query.as_ref().err().cloned());
                self.searching.set(false);
                let Ok(q) = query else { return };
                if q.pattern.is_empty() || !ready {
                    return;
                }
                self.searching.set(true);
                let found =
                    blocking(move || index.read().unwrap_or_else(|e| e.into_inner()).search(&q))
                        .await;
                if self.query_gen.try_with(|g| *g) != Some(generation) {
                    return;
                }
                self.searching.set(false);
                match found {
                    Ok(Ok(result)) => self.results.set(Some(Rc::new(result))),
                    Ok(Err(e)) => self.regex_error.set(Some(e.to_string())),
                    Err(e) => self.regex_error.set(Some(e.to_string())),
                }
            });
        });
        effect(move || {
            let revision = self.revision.get();
            let path = vault.workspace().active_tab();
            let ready = self.index_ready.get();
            let index = self.index.get();
            spawn(async move {
                let Some(path) = path.filter(|_| ready) else {
                    self.backlinks.set(vec![]);
                    return;
                };
                let target = path.clone();
                if let Ok(hits) = blocking(move || {
                    index
                        .read()
                        .unwrap_or_else(|e| e.into_inner())
                        .backlinks_for(&target)
                })
                .await
                    && self.revision.get() == revision
                    && vault.workspace().active_tab() == Some(path)
                {
                    self.backlinks.set(hits)
                }
            });
        });
    }

    pub(super) fn lifecycle_changed(self, vault: VaultStore, state: nsh_core::platform::Lifecycle) {
        use nsh_core::platform::Lifecycle;
        if vault.needs_permission()
            || (state == Lifecycle::Background
                && self.watcher.with(|w| w.as_ref().is_some_and(|w| w.polling)))
        {
            self.stop();
        } else if state == Lifecycle::Active && vault.root().is_some() {
            if self.updates.with(|u| u.is_none()) {
                vault.start_index(false);
            }
            self.refresh(true)
        }
    }
    fn stop(self) {
        self.session.with(|s| *s += 1);
        self.watcher.replace(None);
        self.updates.replace(None);
    }
    pub(super) fn draft(self, path: VaultPath, content: Option<String>) {
        if let Some(tx) = self.updates.get() {
            let _ = tx.unbounded_send(Update::Draft(path, content));
        }
    }
    pub(crate) fn saved(self, p: VaultPath) {
        if let Some(tx) = self.updates.get() {
            let _ = tx.unbounded_send(Update::Saved(p));
        }
    }
    pub(crate) fn refresh(self, config: bool) {
        if let Some(tx) = self.updates.get() {
            let _ = tx.unbounded_send(Update::Batch(VaultFsBatch {
                tree_changed: true,
                config_changed: config,
                ..Default::default()
            }));
        }
    }
    pub(super) fn reset(self) {
        self.conflict.set(None);
        self.pending.set(vec![]);
        self.query.set(String::new());
        self.dir_filter.set(String::new());
        self.close_find();
    }
    pub(super) fn dirty(self, path: VaultPath, unsaved: String, disk: String) {
        let target = ConflictTarget::DirtyBuffer {
            path: path.clone(),
            unsaved,
            disk,
        };
        self.pending.update(|all| {
            all.retain(|t| !matches!(t,ConflictTarget::DirtyBuffer{path:p,..} if *p==path));
            all.push(target.clone());
        });
        if self.conflict.get_untracked().is_none() {
            self.conflict.set(Some(target))
        }
    }
    pub(super) fn start(self, vault: VaultStore, rebuild: bool) {
        let Some(root) = vault.root() else { return };
        self.stop();
        let session = self.session.get();
        let current = move || self.session.try_with(|s| *s) == Some(session);
        self.indexing.set(true);
        self.index_ready.set(false);
        let (tx, mut rx) = mpsc::unbounded();
        self.updates.replace(Some(tx.clone()));
        let cache = nsh_core::cache_dir();
        let tracker = vault.tracker();
        let rules = vault.ignore();
        let ws = vault.workspace();
        for tab in ws.tabs().into_iter().filter(|t| t.dirty) {
            self.draft(tab.path, Some(tab.buffer_source.to_string()));
        }
        spawn(async move {
            let base = root.clone();
            let loaded = blocking(move || {
                let watcher = VaultWatcher::start(&base, rules.clone(), tracker, move |batch| {
                    let _ = tx.unbounded_send(Update::Batch(batch));
                });
                let index = if let Some(dir) = cache.as_ref()
                    && !rebuild
                    && let Ok(index) = VaultIndex::load_or_build(&base, &rules, dir)
                {
                    Ok(index)
                } else {
                    let mut index = VaultIndex::default();
                    index.refresh(&base, &rules).map(|_| {
                        if let Some(dir) = cache {
                            let _ = index.save_cache(&base, &dir);
                        }
                        index
                    })
                };
                (
                    watcher,
                    index.map(|i| {
                        let h = headings(&i);
                        (i, h)
                    }),
                )
            })
            .await;
            if !current() {
                return;
            }
            self.indexing.set(false);
            let Ok((watcher, index)) = loaded else {
                ws.toast("索引任务失败");
                return;
            };
            match watcher {
                Ok(w) => {
                    self.watcher.replace(Some(w));
                }
                Err(e) => ws.toast(format!("无法监听知识库 · {e}")),
            }
            let (index, h) = match index {
                Ok(v) => v,
                Err(e) => {
                    ws.toast(e.to_string());
                    return;
                }
            };
            let index = Arc::new(RwLock::new(index));
            self.index.replace(index.clone());
            ws.set_headings(h);
            self.index_ready.set(true);
            self.revision.update(|v| *v += 1);
            while let Some(update) = rx.next().await {
                if !current() {
                    break;
                }
                let base = root.clone();
                let index = index.clone();
                let config = vault.vault_config();
                let original = config.clone();
                let tabs = ws.tabs();
                let open = if matches!(update, Update::Batch(_)) {
                    tabs.iter()
                        .map(|t| (t.path.clone(), t.saved_source.to_string()))
                        .collect()
                } else {
                    vec![]
                };
                let result = blocking(move || {
                    let mut guard = index.write().unwrap_or_else(|e| e.into_inner());
                    apply_update(&mut guard, update, &base, &config, open)
                })
                .await;
                if !current() {
                    break;
                }
                match result {
                    Ok(Ok(Some(Refresh {
                        tree,
                        headings: h,
                        changed_headings,
                        mut disk,
                        config: new_cfg,
                        assets,
                        config_error,
                    }))) => {
                        if let Some(e) = config_error {
                            ws.toast(e);
                        }
                        if let Some(cfg) = new_cfg
                            && vault.vault_config() == original
                        {
                            vault.external_config(cfg);
                        }
                        if let Some(tree) = tree {
                            vault.replace_tree(tree);
                        }
                        if let Some(h) = h {
                            ws.set_headings(h);
                        } else if !changed_headings.is_empty() {
                            ws.merge_headings(changed_headings);
                        }
                        for tab in tabs {
                            if let Some(content) = disk.remove(&tab.path) {
                                ws.external_note(&tab, content);
                            }
                        }
                        if assets && vault.vault_config().media.auto_transcode_tmp_on_desktop {
                            #[cfg(not(target_os = "android"))]
                            vault.media().scan_assets_tmp();
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(e)) => ws.toast(e.to_string()),
                    Err(e) => ws.toast(e.to_string()),
                }
                self.revision.update(|v| *v += 1);
            }
        });
    }
}

struct Refresh {
    tree: Option<lava_core::vault::VaultTree>,
    headings: Option<Headings>,
    changed_headings: Headings,
    disk: HashMap<VaultPath, PreparedNote>,
    config: Option<VaultConfig>,
    config_error: Option<String>,
    assets: bool,
}

/// Ordinary edits only touch the modified notes. Walk the tree for structural
/// events, manual refresh, resume and changes to the shared ignore rules.
fn apply_update(
    index: &mut VaultIndex,
    update: Update,
    base: &std::path::Path,
    config: &VaultConfig,
    open: Vec<(VaultPath, String)>,
) -> Result<Option<Refresh>, lava_core::vault::VaultIoError> {
    let batch = match update {
        Update::Draft(path, content) => {
            index.set_draft(path, content);
            return Ok(None);
        }
        Update::Saved(path) => {
            index.set_draft(path.clone(), None);
            if !IgnoreRules::new(&config.vault.ignore_patterns).should_ignore(path.as_str())
                && path.to_fs_path(base).is_file()
            {
                index.read_note(base, &path)?;
            }
            return Ok(None);
        }
        Update::Batch(batch) => batch,
    };
    let mut config_error = None;
    let new_cfg = if batch.config_changed {
        match VaultConfig::load_from_vault(base) {
            Ok(cfg) => Some(cfg),
            Err(e) => {
                config_error = Some(e.to_string());
                None
            }
        }
    } else {
        None
    };
    let cfg = new_cfg.as_ref().unwrap_or(config);
    let rules = IgnoreRules::new(&cfg.vault.ignore_patterns);
    let structural = batch.tree_changed
        || cfg.vault != config.vault
        || !batch.removed_notes.is_empty()
        || batch
            .changed_notes
            .iter()
            .any(|p| !index.notes().contains_key(p));
    let (tree, changed) = if structural {
        let tree = scan_vault_tree(base, &rules, &cfg.vault.sort_order)?;
        let diff = index.refresh(base, &rules)?;
        (Some(tree), diff.changed_notes)
    } else {
        (None, vec![])
    };
    // Native changes can share both length and a coarse mtime.
    for path in &batch.changed_notes {
        if !changed.contains(path)
            && !rules.should_ignore(path.as_str())
            && path.to_fs_path(base).is_file()
        {
            index.read_note(base, path)?;
        }
    }
    let disk = open
        .into_iter()
        .filter(|(path, _)| structural || batch.changed_notes.contains(path))
        .filter_map(|(path, saved)| {
            let content = &index.notes().get(&path)?.content;
            if *content == saved {
                return None;
            }
            let note = PreparedNote::new(&path, content.clone());
            Some((path, note))
        })
        .collect();
    let headings = structural.then(|| headings(index));
    let changed_headings = batch
        .changed_notes
        .iter()
        .filter_map(|p| {
            index
                .notes()
                .get(p)
                .map(|n| (p.clone(), n.headings.clone()))
        })
        .collect();
    Ok(Some(Refresh {
        changed_headings,
        tree,
        headings,
        disk,
        config: new_cfg,
        assets: batch.assets_tmp_changed,
        config_error,
    }))
}
