//! Save navigation and panel state on explicit changes, never on a buffer change.
use super::*;
use lava_core::index::vault_key;

impl WorkspaceStore {
    pub(in crate::store) fn restore_session(self, root: &Path) {
        let key = vault_key(root);
        let session = self
            .device
            .with_untracked(|cfg| cfg.session_by_vault.get(&key).cloned().unwrap_or_default());
        self.session_key.replace(key);
        let expanded = self.folder_paths.with(|folders| {
            session
                .expanded_folders
                .iter()
                .filter_map(|s| VaultPath::from_vault_root(s).ok())
                .filter(|p| folders.contains(p))
                .collect()
        });
        self.expanded_folders.set(expanded);
        let snapshot = self.snapshot.get_untracked();
        let notes: HashSet<_> = snapshot.note_paths.iter().collect();
        let existing = |s: &String| {
            VaultPath::from_vault_root(s)
                .ok()
                .filter(|p| notes.contains(p))
        };
        let mut seen = HashSet::new();
        let tabs: Vec<_> = session
            .open_tabs
            .iter()
            .filter_map(existing)
            .filter(|p| seen.insert(p.clone()))
            .filter_map(|p| OpenTab::load(root, p).ok())
            .collect();
        let active = session
            .active_tab
            .as_ref()
            .and_then(existing)
            .filter(|p| tabs.iter().any(|t| &t.path == p))
            .or_else(|| tabs.last().map(|t| t.path.clone()));
        self.back
            .set(session.nav_history.iter().filter_map(existing).collect());
        self.tabs.set(tabs);
        self.active_tab.set(active);
        self.backlinks_open.set(session.backlinks_panel_open);
        self.device.update(|cfg| {
            cfg.last_vault_path = Some(root.to_owned());
            cfg.recent_vaults.insert(0, root.to_owned());
            let mut seen = HashSet::new();
            cfg.recent_vaults.retain(|p| seen.insert(p.clone()));
            cfg.recent_vaults.truncate(8);
        });
        self.persist_session();
    }

    pub fn expanded_folders(self) -> HashSet<VaultPath> {
        self.expanded_folders.get()
    }

    pub fn toggle_folder(self, path: &VaultPath) {
        if !self.folder_paths.with(|folders| folders.contains(path)) {
            return;
        }
        self.expanded_folders.update(|dirs| {
            if !dirs.remove(path) {
                dirs.insert(path.clone());
            }
        });
        self.persist_session();
    }

    pub fn expand_folder_chain(self, dir: &VaultPath) {
        let mut dirs = self.expanded_folders.get_untracked();
        let previous_len = dirs.len();
        let mut path = dir.clone();
        while let Some(parent) = path.parent() {
            dirs.insert(path);
            path = parent;
        }
        if dirs.len() != previous_len {
            self.expanded_folders.set(dirs);
            self.persist_session();
        }
    }

    pub(crate) fn backlinks_open(self) -> bool {
        self.backlinks_open.get()
    }

    pub(crate) fn set_backlinks_open(self, open: bool) {
        if self.backlinks_open.get_untracked() != open {
            self.backlinks_open.set(open);
            self.persist_session();
        }
    }

    pub(super) fn persist_session(self) {
        let key = self.session_key.get();
        if key.is_empty() {
            return;
        }
        let mut cfg = self.device.get_untracked();
        let session = cfg.session_by_vault.entry(key).or_default();
        session.open_tabs = self
            .tabs
            .with_untracked(|tabs| tabs.iter().map(|t| t.path.as_str().to_owned()).collect());
        session.active_tab = self
            .active_tab
            .get_untracked()
            .map(|p| p.as_str().to_owned());
        session.nav_history = self
            .back
            .with_untracked(|history| history.iter().map(|p| p.as_str().to_owned()).collect());
        session.backlinks_panel_open = self.backlinks_open.get_untracked();
        let mut dirs: Vec<_> = self
            .expanded_folders
            .with_untracked(|folders| folders.iter().map(|p| p.as_str().to_owned()).collect());
        dirs.sort();
        session.expanded_folders = dirs;
        if let Some(dir) = data_dir()
            && let Err(e) = cfg.save(&dir.join("device.json"))
        {
            self.toast(format!("无法保存工作区 · {e}"));
        }
        self.device.set(cfg);
    }
}
