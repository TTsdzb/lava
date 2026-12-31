mod formatting;
mod session;
use crate::platform;
use formatting::{AttachedEditor, PendingSave};
use lava_core::{
    completion::CompletionSnapshot,
    config::{DeviceConfig, VaultConfig},
    editor_ops::build_scroll_anchors,
    links::{LinkTarget, VaultPath, slugify_heading_text},
    markdown::{CheckboxState, LavaDocument, parse_note, toggle_checkbox_in_source},
    text_coords::Utf16LineIndex,
    vault::{SelfWriteTracker, VaultNode, VaultNodeKind, VaultTree, atomic_write, checked_path},
};
use nsh_core::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

#[derive(Clone, Debug, Default, Copy, PartialEq, Eq)]
pub enum WorkspaceMode {
    #[default]
    Reading,
    Edit,
    Split,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenTab {
    pub path: VaultPath,
    pub saved_source: Rc<str>,
    /// Source at load or the last explicit save, unaffected by raw autosaves.
    pub(super) clean_source: Rc<str>,
    pub buffer_source: Rc<str>,
    pub dirty: bool,
    pub preview_doc: Rc<LavaDocument>,
    pub line_index: Rc<Utf16LineIndex>,
    pub anchors: Rc<Vec<(usize, f32)>>,
    preview_source: Rc<str>,
    revision: u64,
    needs_format: bool,
}
/// Sendable, fully parsed tab snapshot for external reloads.
pub(super) struct PreparedNote {
    pub source: String,
    doc: LavaDocument,
    coords: Utf16LineIndex,
    anchors: Vec<(usize, f32)>,
}
impl PreparedNote {
    pub fn new(path: &VaultPath, source: String) -> Self {
        Self {
            doc: parse_note(path, &source),
            coords: Utf16LineIndex::new(&source),
            anchors: build_scroll_anchors(&source),
            source,
        }
    }
}
impl OpenTab {
    fn load(root: &Path, path: VaultPath) -> Result<Self, String> {
        if !path.is_note() {
            return Err("请选择 Markdown 笔记。".into());
        }
        let file = checked_path(root, &path).map_err(|e| e.to_string())?;
        let source =
            fs::read_to_string(file).map_err(|e| format!("无法打开 {} · {e}", path.as_str()))?;
        let prepared = PreparedNote::new(&path, source);
        Ok(Self::from_prepared(path, prepared))
    }
    fn from_prepared(path: VaultPath, note: PreparedNote) -> Self {
        let source: Rc<str> = note.source.into();
        Self {
            preview_doc: Rc::new(note.doc),
            line_index: Rc::new(note.coords),
            anchors: Rc::new(note.anchors),
            dirty: false,
            saved_source: source.clone(),
            clean_source: source.clone(),
            preview_source: source.clone(),
            buffer_source: source,
            revision: 0,
            needs_format: false,
            path,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightboxState {
    pub src: String,
    pub alt: String,
    pub file_size_bytes: Option<u64>,
    pub format_label: String,
    pub zoom: f32,
    pub index: usize,
    pub total: usize,
}

type Marker = (VaultPath, usize);
#[derive(Clone, Copy)]
pub struct WorkspaceStore {
    root: Signal<Option<PathBuf>>,
    tracker: Stored<Arc<SelfWriteTracker>>,
    device: Signal<DeviceConfig>,
    session_key: Stored<String>,
    backlinks_open: Signal<bool>,
    folder_paths: Stored<HashSet<VaultPath>>,
    expanded_folders: Signal<HashSet<VaultPath>>,
    tabs: Signal<Vec<OpenTab>>,
    owner: Stored<Owner>,
    config: Signal<VaultConfig>,
    composing: Signal<bool>,
    editor: Stored<Option<AttachedEditor>>,
    pending_explicit_save: Stored<Option<PendingSave>>,
    generation: Stored<u64>,
    timers: Stored<HashMap<VaultPath, Vec<Spawned<()>>>>,
    snapshot: Signal<Rc<CompletionSnapshot>>,
    search: super::SearchStore,
    active_tab: Signal<Option<VaultPath>>,
    mode: Signal<WorkspaceMode>,
    back: Signal<Vec<VaultPath>>,
    forward: Signal<Vec<VaultPath>>,
    anchor: Signal<Option<String>>,
    callouts: Signal<HashMap<Marker, bool>>,
    spoilers: Signal<HashSet<Marker>>,
    lightbox: Signal<Option<LightboxState>>,
    gallery: Stored<Vec<LightboxState>>,
    status_toast: Signal<Option<SharedString>>,
}

impl WorkspaceStore {
    pub(super) fn new(
        root: Signal<Option<PathBuf>>,
        tracker: Stored<Arc<SelfWriteTracker>>,
        config: Signal<VaultConfig>,
        search: super::SearchStore,
        device: Signal<DeviceConfig>,
    ) -> Self {
        Self {
            owner: stored(Owner::current()),
            config,
            composing: signal(false),
            editor: stored(None),
            pending_explicit_save: stored(None),
            generation: stored(0),
            timers: stored(HashMap::new()),
            snapshot: signal_with(Rc::default(), SignalEquals::Never),
            search,
            root,
            tracker,
            device,
            session_key: stored(String::new()),
            backlinks_open: signal(false),
            folder_paths: stored(HashSet::new()),
            expanded_folders: signal(HashSet::new()),
            tabs: signal(vec![]),
            active_tab: signal(None),
            mode: signal(WorkspaceMode::Reading),
            back: signal(vec![]),
            forward: signal(vec![]),
            anchor: signal_with(None, SignalEquals::Never),
            callouts: signal(HashMap::new()),
            spoilers: signal(HashSet::new()),
            lightbox: signal(None),
            gallery: stored(vec![]),
            status_toast: signal(None),
        }
    }
    pub fn tabs(self) -> Vec<OpenTab> {
        self.tabs.get()
    }
    pub fn active_tab(self) -> Option<VaultPath> {
        self.active_tab.get()
    }
    pub fn current(self) -> Option<OpenTab> {
        let p = self.active_tab()?;
        self.tabs
            .with(|tabs| tabs.iter().find(|t| t.path == p).cloned())
    }
    pub fn mode(self) -> WorkspaceMode {
        match self.mode.get() {
            WorkspaceMode::Split if !crate::ui::theme::WindowClass::current().wide() => {
                WorkspaceMode::Edit
            }
            mode => mode,
        }
    }
    pub fn set_mode(self, m: WorkspaceMode) {
        if self.mode() != WorkspaceMode::Reading
            && m == WorkspaceMode::Reading
            && (self.defer(PendingSave::Read)
                || self
                    .current()
                    .is_some_and(|t| !self.flush_pending_edits(&t)))
        {
            return;
        }
        self.mode.set(m)
    }
    pub fn status_toast(self) -> Option<SharedString> {
        self.status_toast.get()
    }
    pub fn toast(self, msg: impl Into<SharedString>) {
        self.status_toast.try_set(Some(msg.into()));
    }
    pub fn dismiss(self) {
        self.status_toast.set(None)
    }
    pub fn anchor(self) -> Option<String> {
        self.anchor.get()
    }
    pub fn can_back(self) -> bool {
        self.back.with(|v| !v.is_empty())
    }
    pub fn can_forward(self) -> bool {
        self.forward.with(|v| !v.is_empty())
    }
    pub fn go_back(self) {
        if self.defer(PendingSave::Back) {
            return;
        }
        self.navigate(self.back, self.forward)
    }
    pub fn go_forward(self) {
        if self.defer(PendingSave::Forward) {
            return;
        }
        self.navigate(self.forward, self.back)
    }
    fn navigate(self, from: Signal<Vec<VaultPath>>, to: Signal<Vec<VaultPath>>) {
        if let Some(path) = from.with(|v| v.last().cloned()) {
            let previous = self.active_tab();
            if self.load(path) {
                from.update(|v| {
                    v.pop();
                });
                if let Some(p) = previous {
                    to.update(|v| v.push(p));
                }
                self.persist_session();
            }
        }
    }
    fn load(self, path: VaultPath) -> bool {
        let Some(root) = self.root.get() else {
            return false;
        };
        if self.is_composing() {
            return false;
        }
        if let Some(t) = self.current()
            && t.path != path
            && !self.flush_pending_edits(&t)
        {
            return false;
        }
        if self
            .tabs
            .with(|tabs| tabs.iter().any(|t| t.path == path && t.dirty))
        {
            self.active_tab.set(Some(path));
            self.anchor.set(None);
            return true;
        }
        match OpenTab::load(&root, path.clone()) {
            Ok(tab) => {
                self.snapshot.update(|snapshot| {
                    Rc::make_mut(snapshot)
                        .headings_by_note
                        .insert(path.clone(), tab.preview_doc.headings.clone());
                });
                self.tabs.update(|v| {
                    if let Some(t) = v.iter_mut().find(|t| t.path == path) {
                        *t = tab;
                    } else {
                        v.push(tab);
                    }
                });
                self.active_tab.set(Some(path));
                self.anchor.set(None);
                true
            }
            Err(e) => {
                self.toast(e);
                false
            }
        }
    }
    pub fn open_note(self, path: VaultPath) {
        if self.defer(PendingSave::Open(path.clone())) {
            return;
        }
        let old = self.active_tab();
        if self.load(path.clone()) && old.as_ref() != Some(&path) {
            if let Some(p) = old {
                self.back.update(|v| v.push(p));
            }
            self.forward.set(vec![]);
            self.persist_session();
        }
    }
    pub fn close_tab(self, path: &VaultPath) {
        let tabs = self.tabs();
        let Some(i) = tabs.iter().position(|t| &t.path == path) else {
            return;
        };
        let active = self.active_tab().as_ref() == Some(path);
        if active && self.defer(PendingSave::Close) {
            return;
        }
        if !self.flush_pending_edits(&tabs[i]) {
            return;
        }
        self.cancel_timers(path);
        self.tabs.update(|v| {
            v.remove(i);
        });
        if self.active_tab().as_ref() == Some(path) {
            self.active_tab.set(self.tabs.with(|v| {
                v.get(i.min(v.len().saturating_sub(1)))
                    .map(|t| t.path.clone())
            }));
            self.anchor.set(None);
        }
        if self.active_tab().is_none() {
            self.mode.set(WorkspaceMode::Reading);
            self.search.close_find();
        }
        self.persist_session();
    }
    pub fn close_other_tabs(self) {
        let Some(active) = self.active_tab() else {
            return;
        };
        let tabs = self.tabs();
        let others = tabs.iter().filter(|tab| tab.path != active);
        for tab in others.clone() {
            if !self.flush_pending_edits(tab) {
                return;
            }
        }
        for tab in others {
            self.cancel_timers(&tab.path);
        }
        self.tabs
            .update(|tabs| tabs.retain(|tab| tab.path == active));
        self.persist_session();
    }
    pub fn open_link(self, url: &str) {
        let Some(base) = self.active_tab() else {
            return;
        };
        if let Some(target) = LinkTarget::resolve(&base, url) {
            self.open_target(target)
        } else {
            self.toast("无效的库内链接。")
        }
    }
    pub fn open_target(self, target: LinkTarget) {
        match target {
            LinkTarget::External(s) => platform::open_external_url(&s),
            LinkTarget::AnchorOnly(a) => self.jump(&a),
            LinkTarget::Vault { path, anchor } => {
                self.open_note(path.clone());
                if self.active_tab() == Some(path)
                    && let Some(a) = anchor
                {
                    self.jump(&a);
                }
            }
        }
    }
    pub fn jump(self, fragment: &str) {
        let Some(tab) = self.current() else { return };
        let anchor = slugify_heading_text(&lava_core::links::decode_fragment(fragment));
        if tab.preview_doc.headings.iter().any(|h| h.anchor == anchor) {
            let parents = tab.preview_doc.callouts_for_heading(&anchor);
            if !parents.is_empty() {
                self.callouts.update(|states| {
                    for at in parents {
                        states.insert((tab.path.clone(), at), true);
                    }
                });
            }
            self.anchor.set(Some(anchor));
        } else {
            self.toast("没有找到对应的标题。")
        }
    }
    pub fn expanded(self, at: usize, default: bool) -> bool {
        self.active_tab()
            .and_then(|p| self.callouts.with(|v| v.get(&(p, at)).copied()))
            .unwrap_or(default)
    }
    pub fn toggle_callout(self, at: usize) {
        if let Some(p) = self.active_tab() {
            let default = self
                .current()
                .is_some_and(|t| t.preview_doc.callout_expanded(at));
            self.callouts.update(|v| {
                let open = v.entry((p, at)).or_insert(default);
                *open = !*open;
            });
        }
    }
    pub fn revealed(self, at: usize) -> bool {
        self.active_tab()
            .is_some_and(|p| self.spoilers.with(|set| set.contains(&(p, at))))
    }
    pub fn toggle_spoiler(self, at: usize) {
        if let Some(p) = self.active_tab() {
            self.spoilers.update(|set| {
                if !set.remove(&(p.clone(), at)) {
                    set.insert((p, at));
                }
            });
        }
    }
    pub fn is_composing(self) -> bool {
        self.composing.get()
    }
    pub fn set_composing(self, value: bool) {
        if self.is_composing() == value {
            return;
        }
        self.composing.set(value);
        if !value && let Some(action) = self.pending_explicit_save.with(Option::take) {
            self.resume(action);
        }
        if let Some(tab) = self.current() {
            self.schedule(&tab)
        }
    }
    pub fn update_buffer(self, text: String) -> Rc<str> {
        let Some(tab) = self.current() else {
            return text.into();
        };
        self.replace_buffer(tab, text, true).buffer_source
    }
    fn replace_buffer(self, mut tab: OpenTab, text: String, schedule: bool) -> OpenTab {
        if tab.buffer_source.as_ref() == text {
            return tab;
        }
        tab.line_index = Rc::new(Utf16LineIndex::new(&text));
        tab.buffer_source = text.into();
        tab.dirty = tab.buffer_source != tab.saved_source;
        if !tab.dirty {
            self.search.draft(tab.path.clone(), None);
        }
        tab.revision = self.generation.with(|n| {
            *n += 1;
            *n
        });
        tab.needs_format = schedule && tab.buffer_source != tab.clean_source;
        if schedule {
            self.schedule(&tab)
        } else {
            self.cancel_timers(&tab.path)
        }
        self.tabs.update(|tabs| {
            if let Some(old) = tabs.iter_mut().find(|t| t.path == tab.path) {
                *old = tab.clone()
            }
        });
        tab
    }
    fn cancel_timers(self, path: &VaultPath) {
        if let Some(timers) = self.timers.with(|map| map.remove(path)) {
            for timer in timers {
                timer.cancel()
            }
        }
    }
    fn pending(self, path: &VaultPath, revision: u64) -> Option<OpenTab> {
        if self.is_composing() && self.active_tab().as_ref() == Some(path) {
            return None;
        }
        self.tabs.with(|tabs| {
            tabs.iter()
                .find(|t| &t.path == path && t.revision == revision)
                .cloned()
        })
    }
    // Attach both jobs to the workspace, so hiding the editor or switching
    // tabs cannot cancel a pending save. Never apply a job to the active tab by accident.
    fn schedule(self, tab: &OpenTab) {
        self.cancel_timers(&tab.path);
        if self.is_composing() {
            return;
        }
        let revision = tab.revision;
        let delay = self.config.with_untracked(|c| c.editor.auto_save_delay_ms);
        self.owner.get().run(|| {
            let mut timers = vec![];
            if tab.preview_source != tab.buffer_source {
                let path = tab.path.clone();
                timers.push(set_timeout(Duration::from_millis(150), move || {
                    if let Some(t) = self.pending(&path, revision) {
                        self.parse_preview(t)
                    }
                }));
            }
            if tab.dirty {
                let path = tab.path.clone();
                timers.push(set_timeout(Duration::from_millis(delay), move || {
                    if let Some(t) = self.pending(&path, revision) {
                        self.save(&t);
                    }
                }));
            }
            self.timers.with(|map| map.insert(tab.path.clone(), timers));
        });
    }
    fn parse_preview(self, tab: OpenTab) {
        let source = tab.buffer_source.to_string();
        let note = tab.path.clone();
        self.search
            .draft(note.clone(), tab.dirty.then(|| source.clone()));
        spawn(async move {
            let Ok((doc, anchors)) =
                blocking(move || (parse_note(&note, &source), build_scroll_anchors(&source))).await
            else {
                return;
            };
            if self.pending(&tab.path, tab.revision).is_none() {
                return;
            }
            self.snapshot.update(|snapshot| {
                Rc::make_mut(snapshot)
                    .headings_by_note
                    .insert(tab.path.clone(), doc.headings.clone());
            });
            self.tabs.update(|tabs| {
                if let Some(t) = tabs.iter_mut().find(|t| t.path == tab.path) {
                    t.preview_doc = Rc::new(doc);
                    t.preview_source = t.buffer_source.clone();
                    t.anchors = Rc::new(anchors);
                }
            });
        });
    }
    pub fn save_active_note(self) {
        if !self.defer(PendingSave::Save)
            && let Some(tab) = self.current()
        {
            self.explicit_save(&tab);
        }
    }
    pub(crate) fn save_all(self) -> bool {
        self.tabs().iter().all(|t| self.flush_pending_edits(t))
    }
    pub(super) fn flush_pending_edits(self, tab: &OpenTab) -> bool {
        if tab.needs_format {
            self.explicit_save(tab)
        } else if tab.dirty {
            self.save(tab)
        } else {
            true
        }
    }
    fn save(self, tab: &OpenTab) -> bool {
        if self.is_composing() && self.active_tab().as_ref() == Some(&tab.path) {
            return false;
        }
        if !tab.dirty {
            return true;
        }
        if !self.write_checked(tab, &tab.buffer_source) {
            return false;
        }
        self.mark_saved(tab);
        true
    }
    fn mark_saved(self, tab: &OpenTab) {
        self.tabs.update(|tabs| {
            if let Some(t) = tabs.iter_mut().find(|t| t.path == tab.path) {
                t.saved_source = tab.buffer_source.clone();
                t.dirty = false;
            }
        });
        self.cancel_timers(&tab.path);
        if tab.preview_source != tab.buffer_source {
            let mut saved = tab.clone();
            saved.dirty = false;
            self.owner.get().run(|| self.parse_preview(saved));
        }
    }
    fn write_checked(self, tab: &OpenTab, source: &str) -> bool {
        let Some(root) = self.root.get() else {
            return false;
        };
        let Ok(path) = checked_path(&root, &tab.path) else {
            self.toast("笔记不可用。");
            return false;
        };
        let disk = fs::read_to_string(&path);
        if !disk.as_ref().is_ok_and(|s| s == tab.saved_source.as_ref()) {
            if tab.dirty
                && let Ok(disk) = disk
            {
                self.search
                    .dirty(tab.path.clone(), tab.buffer_source.to_string(), disk);
            }
            self.toast(if tab.dirty {
                "笔记已在外部更改，未覆盖磁盘文件。"
            } else {
                "笔记已在外部更改，重新打开后再试。"
            });
            return false;
        }
        if let Err(e) = self
            .tracker
            .with(|tracker| atomic_write(&path, source.as_bytes(), Some(tracker)))
        {
            self.toast(format!("保存失败 · {e}"));
            return false;
        }
        self.search.saved(tab.path.clone());
        true
    }
    fn write_and_reload(self, tab: &OpenTab, source: &str) -> bool {
        self.write_checked(tab, source) && self.load(tab.path.clone())
    }
    pub fn toggle_checkbox(self, at: usize, next: CheckboxState) {
        let Some(tab) = self.current() else { return };
        if self.is_composing() || tab.preview_source != tab.buffer_source {
            self.toast("预览正在更新，请稍后重试。");
            return;
        }
        let Some(updated) = toggle_checkbox_in_source(&tab.buffer_source, at, next) else {
            self.toast("任务位置已变化。");
            return;
        };
        if tab.dirty {
            self.update_buffer(updated);
            return;
        }
        self.write_and_reload(&tab, &updated);
    }

    pub(super) fn index_tree(&self, tree: &VaultTree) {
        fn collect(
            nodes: &[VaultNode],
            notes: &mut Vec<VaultPath>,
            folders: &mut HashSet<VaultPath>,
        ) {
            for n in nodes {
                match n.kind {
                    VaultNodeKind::Note => notes.push(n.path.clone()),
                    VaultNodeKind::Directory => {
                        folders.insert(n.path.clone());
                        collect(&n.children, notes, folders);
                    }
                }
            }
        }
        let mut snapshot = CompletionSnapshot {
            asset_paths: tree.asset_paths.clone(),
            ..Default::default()
        };
        self.folder_paths.with(|folders| {
            folders.clear();
            collect(&tree.nodes, &mut snapshot.note_paths, folders);
        });
        self.snapshot.set(Rc::new(snapshot));
    }
    pub(super) fn merge_headings(
        self,
        headings: HashMap<VaultPath, Vec<lava_core::links::HeadingEntry>>,
    ) {
        self.snapshot
            .update(|s| Rc::make_mut(s).headings_by_note.extend(headings));
    }
    pub(super) fn set_headings(
        self,
        mut headings: HashMap<VaultPath, Vec<lava_core::links::HeadingEntry>>,
    ) {
        for tab in self.tabs() {
            headings.insert(tab.path, tab.preview_doc.headings.clone());
        }
        self.snapshot
            .update(|s| Rc::make_mut(s).headings_by_note = headings);
    }
    pub(super) fn external_note(self, previous: &OpenTab, note: PreparedNote) {
        let Some(tab) = self.tabs().into_iter().find(|t| t.path == previous.path) else {
            return;
        };
        if tab.saved_source != previous.saved_source || note.source == tab.saved_source.as_ref() {
            return;
        }
        if tab.dirty || (self.is_composing() && Some(&tab.path) == self.active_tab().as_ref()) {
            self.search
                .dirty(tab.path, tab.buffer_source.to_string(), note.source);
        } else {
            self.replace_saved(tab.path, note);
        }
    }
    pub(crate) fn reload_note(self, path: VaultPath, source: String) {
        let note = PreparedNote::new(&path, source);
        self.replace_saved(path, note);
    }
    fn replace_saved(self, path: VaultPath, note: PreparedNote) {
        self.search.draft(path.clone(), None);
        self.cancel_timers(&path);
        let tab = OpenTab::from_prepared(path.clone(), note);
        self.snapshot.update(|s| {
            Rc::make_mut(s)
                .headings_by_note
                .insert(path.clone(), tab.preview_doc.headings.clone());
        });
        self.tabs.update(|tabs| {
            if let Some(t) = tabs.iter_mut().find(|t| t.path == path) {
                *t = tab
            }
        });
    }
    pub fn completion_snapshot(self) -> Rc<CompletionSnapshot> {
        self.snapshot.get()
    }

    pub fn lightbox(self) -> Option<LightboxState> {
        self.lightbox.get()
    }
    pub fn show_gallery(self, mut images: Vec<LightboxState>, index: usize) {
        let total = images.len();
        for (i, img) in images.iter_mut().enumerate() {
            img.index = i;
            img.total = total;
        }
        self.lightbox.set(images.get(index).cloned());
        self.gallery.replace(images);
    }
    pub fn step_image(self, delta: isize) {
        if let Some(img) = self.lightbox()
            && img.total > 0
        {
            let next = (img.index as isize + delta).rem_euclid(img.total as isize) as usize;
            self.lightbox
                .set(self.gallery.with(|v| v.get(next).cloned()));
        }
    }
    pub fn zoom(self, scale: f32) {
        self.lightbox.update(|img| {
            if let Some(img) = img {
                img.zoom = scale.clamp(1., 5.);
            }
        })
    }
    pub fn close_lightbox(self) {
        self.lightbox.set(None);
        self.gallery.replace(vec![]);
    }

    pub(super) fn reset(self) {
        for path in self.tabs().iter().map(|t| &t.path) {
            self.cancel_timers(path)
        }
        self.mode.set(WorkspaceMode::Reading);
        self.folder_paths.with(HashSet::clear);
        self.expanded_folders.set(HashSet::new());
        self.tabs.set(vec![]);
        self.active_tab.set(None);
        self.anchor.set(None);
        self.back.set(vec![]);
        self.forward.set(vec![]);
        self.callouts.set(HashMap::new());
        self.spoilers.set(HashSet::new());
        self.close_lightbox();
        self.dismiss();
    }
    pub(super) fn paths_changed(self, old: &VaultPath, new: Option<&VaultPath>) {
        let Some(root) = self.root.get() else { return };
        let remap = |p: &VaultPath| match p.rebase(old, new.unwrap_or(old)) {
            Some(mapped) => new.map(|_| mapped),
            None => Some(p.clone()),
        };
        let active = self.active_tab().as_ref().and_then(remap);
        for history in [self.back, self.forward] {
            history.update(|v| *v = v.iter().filter_map(remap).collect());
        }
        self.expanded_folders
            .update(|dirs| *dirs = dirs.iter().filter_map(remap).collect());
        let mut tabs = vec![];
        for tab in self.tabs() {
            if let Some(path) = remap(&tab.path) {
                if new.is_none() {
                    // A native trash request can finish after another tab was edited.
                    tabs.push(tab);
                    continue;
                }
                match OpenTab::load(&root, path) {
                    Ok(t) => tabs.push(t),
                    Err(e) => self.toast(e),
                }
            } else {
                self.cancel_timers(&tab.path);
            }
        }
        self.active_tab.set(
            active
                .filter(|p| tabs.iter().any(|t| &t.path == p))
                .or_else(|| tabs.last().map(|t| t.path.clone())),
        );
        self.tabs.set(tabs);
        self.callouts.set(HashMap::new());
        self.spoilers.set(HashSet::new());
        self.persist_session();
        self.anchor.set(None);
    }
}
