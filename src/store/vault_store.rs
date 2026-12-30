mod storage;
use super::WorkspaceStore;
use crate::platform;
use lava_core::{
    config::{DeviceConfig, VaultConfig},
    links::VaultPath,
    vault::{
        self, ConflictInfo, IgnoreRules, SelfWriteTracker, VaultTree, checked_path, scan_vault_tree,
    },
};
use nsh_core::prelude::*;
use std::{path::PathBuf, rc::Rc, sync::Arc};
use storage::StorageAccess;

#[derive(Clone, Copy)]
pub struct VaultStore {
    vault_root: Signal<Option<PathBuf>>,
    vault_config: Signal<VaultConfig>,
    device_config: Signal<DeviceConfig>,
    pub(crate) storage: StorageAccess,
    pub(crate) theme: super::ThemeStore,
    pub(crate) owner: Stored<Owner>,
    tracker: Stored<Arc<SelfWriteTracker>>,
    tree: Signal<Rc<VaultTree>>,
    workspace: WorkspaceStore,
    search: super::SearchStore,
    pub(super) media_state: super::media_store::MediaState,
}
impl VaultStore {
    pub fn new(device: DeviceConfig) -> Self {
        Self::with_storage(
            device,
            platform::storage_permission_status,
            platform::shared_storage_root(),
        )
    }
    pub(crate) fn with_storage(
        device: DeviceConfig,
        probe: fn() -> platform::StoragePermissionStatus,
        shared_root: Option<PathBuf>,
    ) -> Self {
        let vault_root = signal(None);
        let defaults = VaultConfig::default();
        let theme = super::ThemeStore::new(&defaults.theme, device.android_follow_wallpaper_color);
        let vault_config = signal(defaults);
        let device_config = signal(device);
        let tracker = stored(Arc::new(SelfWriteTracker::default()));
        let search = super::SearchStore::new();
        let vault = Self {
            search,
            storage: StorageAccess::new(probe, shared_root),
            owner: stored(Owner::current()),
            vault_root,
            tracker,
            vault_config,
            device_config,
            theme,
            tree: signal(Rc::default()),
            workspace: WorkspaceStore::new(
                vault_root,
                tracker,
                vault_config,
                search,
                device_config,
            ),
            media_state: super::media_store::MediaState::new(),
        };
        search.bind(vault);
        effect(move || {
            let state = lifecycle();
            spawn(async move {
                if state == nsh_core::platform::Lifecycle::Active {
                    vault.recheck_permission();
                }
                search.lifecycle_changed(vault, state);
            });
        });
        vault
    }
    pub fn search(self) -> super::SearchStore {
        self.search
    }
    pub fn start_index(self, rebuild: bool) {
        self.owner.get().run(|| self.search.start(self, rebuild));
    }
    pub(super) fn external_config(self, cfg: VaultConfig) {
        let changed =
            self.vault_config.get_untracked().vault.ignore_patterns != cfg.vault.ignore_patterns;
        self.theme.apply(&cfg.theme);
        self.vault_config.set(cfg);
        if changed {
            self.start_index(false);
            self.search.refresh(false);
        }
    }
    pub(super) fn replace_tree(self, tree: VaultTree) {
        if self.tree.get_untracked().as_ref() != &tree {
            self.workspace.index_tree(&tree);
            self.tree.set(Rc::new(tree));
        }
    }
    pub fn save_device(self, cfg: DeviceConfig) {
        if let Some(dir) = data_dir()
            && let Err(e) = cfg.save(&dir.join("device.json"))
        {
            self.workspace.toast(e.to_string());
            return;
        }
        self.set_device_config(cfg);
    }
    pub fn root(self) -> Option<PathBuf> {
        self.vault_root.get()
    }
    pub fn vault_config(self) -> VaultConfig {
        self.vault_config.get()
    }
    pub fn device_config(self) -> DeviceConfig {
        self.device_config.get()
    }
    pub fn set_device_config(self, config: DeviceConfig) {
        self.theme
            .set_follow_system_wallpaper(config.android_follow_wallpaper_color);
        self.device_config.set(config);
    }
    pub fn update_vault_config(self, f: impl FnOnce(&mut VaultConfig)) -> bool {
        let mut cfg = self.vault_config.get_untracked();
        f(&mut cfg);
        if let Some(root) = self.root()
            && let Err(e) = self
                .tracker
                .with(|tracker| cfg.save_to_vault(&root, Some(tracker)))
        {
            self.workspace.toast(format!("无法保存知识库设置 · {e}"));
            return false;
        }
        self.external_config(cfg);
        true
    }
    pub fn shortcut_for(self, key: &str, default: &str) -> String {
        self.device_config.with(|c| {
            c.shortcuts
                .get(key)
                .cloned()
                .unwrap_or_else(|| default.into())
        })
    }
    pub fn set_shortcut(self, key: &str, binding: String) {
        let mut cfg = self.device_config.get_untracked();
        cfg.shortcuts.insert(key.into(), binding);
        self.save_device(cfg);
    }
    pub fn set_split_ratio(self, ratio: f32) {
        let mut cfg = self.device_config.get_untracked();
        if cfg.window.split_ratio != ratio {
            cfg.window.split_ratio = ratio;
            self.save_device(cfg);
        }
    }
    pub fn workspace(self) -> WorkspaceStore {
        self.workspace
    }
    pub fn tree(self) -> Rc<VaultTree> {
        self.tree.get()
    }
    pub fn pending_assets_tmp_count(self) -> usize {
        self.tree().pending_assets_tmp_count
    }
    pub fn note_count(self) -> usize {
        self.tree().note_count
    }
    pub fn conflicts(self) -> Vec<ConflictInfo> {
        self.tree().conflicts.clone()
    }
    pub fn toast_message(self) -> Option<SharedString> {
        self.workspace.status_toast()
    }
    pub(super) fn ignore(self) -> IgnoreRules {
        IgnoreRules::new(&self.vault_config().vault.ignore_patterns)
    }
    pub fn open_vault(self, root: PathBuf) {
        if !self.storage.allows(&root) {
            self.request_access();
            return;
        }
        match VaultConfig::load_from_vault(&root) {
            Ok(config) => self.open(root, config),
            Err(e) => self.workspace.toast(format!("无法读取知识库配置 · {e}")),
        }
    }
    pub fn open(self, root: PathBuf, config: VaultConfig) {
        let rules = IgnoreRules::new(&config.vault.ignore_patterns);
        match scan_vault_tree(&root, &rules, &config.vault.sort_order) {
            Ok(tree) => {
                if !self.workspace.save_all() {
                    return;
                }
                batch(|| {
                    self.workspace.reset();
                    self.search.reset();
                    self.workspace.index_tree(&tree);
                    self.tree.set(Rc::new(tree));
                    self.theme.apply(&config.theme);
                    self.theme.set_follow_system_wallpaper(
                        self.device_config
                            .get_untracked()
                            .android_follow_wallpaper_color,
                    );
                    self.vault_config.set(config);
                    self.workspace.restore_session(&root);
                    self.vault_root.set(Some(root));
                    self.start_index(false);
                    self.media().vault_opened();
                });
            }
            Err(e) => self.workspace.toast(e.to_string()),
        }
    }
    pub fn refresh(self) {
        let Some(root) = self.root() else { return };
        match scan_vault_tree(&root, &self.ignore(), &self.vault_config().vault.sort_order) {
            Ok(t) => {
                self.replace_tree(t);
                self.search.refresh(false)
            }
            Err(e) => self.workspace.toast(e.to_string()),
        }
    }
    pub fn toggle_sort(self) {
        self.vault_config.update(|cfg| {
            cfg.vault.sort_order = if cfg.vault.sort_order == "name_desc" {
                "name_asc"
            } else {
                "name_desc"
            }
            .into()
        });
        self.refresh();
    }
    pub fn create_note(self, dir: &VaultPath, title: &str) -> bool {
        let Some(root) = self.root() else {
            return false;
        };
        match self
            .tracker
            .with(|t| vault::create_note(&root, dir, title, &self.vault_config(), Some(t)))
        {
            Ok(path) => {
                self.refresh();
                self.workspace.expand_folder_chain(dir);
                self.workspace.open_note(path);
                true
            }
            Err(e) => {
                self.workspace.toast(e.to_string());
                false
            }
        }
    }
    pub fn create_folder(self, parent: &VaultPath, name: &str) -> bool {
        let Some(root) = self.root() else {
            return false;
        };
        if self
            .ignore()
            .should_ignore(&format!("{}/{name}", parent.as_str()))
        {
            self.workspace.toast("该目录已被忽略。");
            return false;
        }
        match vault::create_folder(&root, parent, name) {
            Ok(_) => {
                self.refresh();
                self.workspace.expand_folder_chain(parent);
                true
            }
            Err(e) => {
                self.workspace.toast(e.to_string());
                false
            }
        }
    }
    pub fn rename_path(self, old: &VaultPath, new: &VaultPath) -> bool {
        let Some(root) = self.root() else {
            return false;
        };
        if !self.workspace.save_all() {
            return false;
        }
        match self
            .tracker
            .with(|t| vault::rename_or_move_path(&root, old, new, &self.ignore(), Some(t)))
        {
            Ok(report) => {
                self.workspace.toast(format!(
                    "已移动/重命名并更新 {} 处库内链接",
                    report.rewritten_links
                ));
                self.workspace.paths_changed(old, Some(new));
                self.refresh();
                true
            }
            Err(e) => {
                self.workspace.toast(e.to_string());
                false
            }
        }
    }
    pub fn delete_path(self, path: VaultPath) {
        let Some(root) = self.root() else { return };
        if path.parent().is_none() || self.ignore().should_ignore(path.as_str()) {
            self.workspace.toast("不能删除该路径。");
            return;
        }
        let Ok(disk) = checked_path(&root, &path) else {
            self.workspace.toast("路径不可用。");
            return;
        };
        if !self.workspace.save_all() {
            return;
        }
        let trash = self.vault_config().vault.use_trash_on_desktop;
        // Dismissing the confirmation dialog must not cancel a pending native request.
        self.owner.get().run(|| {
            spawn(async move {
                let result = platform::trash_or_delete_path(disk, trash).await;
                if self.root().as_ref() != Some(&root) {
                    return;
                }
                match result {
                    Ok(()) => {
                        self.workspace.paths_changed(&path, None);
                        self.refresh();
                        self.workspace.toast("已删除。");
                    }
                    Err(e) => self.workspace.toast(format!("删除失败 · {e}")),
                }
            })
        });
    }
}

impl VaultStore {
    pub fn media(self) -> super::MediaStore {
        super::MediaStore {
            vault: self,
            state: self.media_state,
        }
    }
    pub(crate) fn tracker(self) -> Arc<SelfWriteTracker> {
        self.tracker.get()
    }
    #[cfg(not(target_os = "android"))]
    pub(super) fn set_ffmpeg_path(self, path: PathBuf) -> bool {
        let mut device = self.device_config();
        device.ffmpeg_path = Some(path);
        if let Some(dir) = data_dir()
            && let Err(e) = device.save(&dir.join("device.json"))
        {
            self.workspace.toast(format!("无法保存路径 · {e}"));
            return false;
        }
        self.set_device_config(device);
        true
    }
}
