use super::*;
use crate::platform::{StoragePermissionStatus, private_vault_path};
use std::{fs, path::Path};

#[derive(Clone, Copy)]
pub(crate) struct StorageAccess {
    probe: fn() -> StoragePermissionStatus,
    status: Signal<StoragePermissionStatus>,
    pub(crate) shared_root: Stored<Option<PathBuf>>,
    pub(crate) browser: Signal<Option<PathBuf>>,
}

impl StorageAccess {
    pub(super) fn new(
        probe: fn() -> StoragePermissionStatus,
        shared_root: Option<PathBuf>,
    ) -> Self {
        Self {
            probe,
            status: signal(probe()),
            shared_root: stored(shared_root),
            browser: signal(None),
        }
    }

    pub(crate) fn granted(self) -> bool {
        self.status.get() == StoragePermissionStatus::Granted
    }

    pub(super) fn allows(self, path: &Path) -> bool {
        self.granted() || path == private_vault_path()
    }
}

impl VaultStore {
    pub(crate) fn startup(self) {
        let explicit = std::env::var_os("LAVA_VAULT").map(PathBuf::from);
        let last = self.device_config().last_vault_path;
        if let Some(root) =
            explicit.or_else(|| last.filter(|p| self.storage.allows(p) && p.read_dir().is_ok()))
            && self.storage.allows(&root)
        {
            self.open_vault(root);
        }
    }

    pub(super) fn recheck_permission(self) {
        let status = (self.storage.probe)();
        if status == self.storage.status.get_untracked() {
            return;
        }
        self.storage.status.set(status);
        if !self.storage.granted() {
            self.storage.browser.set(None);
        } else if self.root().is_none() {
            self.startup();
        }
    }

    pub(crate) fn request_access(self) {
        self.owner.get().run(|| {
            spawn(async move {
                platform::request_storage_permission().await;
                self.recheck_permission();
            });
        });
    }

    pub(crate) fn needs_permission(self) -> bool {
        !self.storage.granted() && self.root().as_ref() != Some(&private_vault_path())
    }

    pub(crate) fn choose_folder(self) {
        if !self.storage.granted() {
            self.request_access();
        } else if let Some(root) = self.storage.shared_root.get() {
            self.storage.browser.set(Some(root));
        } else {
            self.owner.get().run(|| {
                platform::open_vault_dialog(move |picked| match picked {
                    Ok(Some(path)) => self.open_vault(path),
                    Ok(None) => self.workspace.dismiss(),
                    Err(_) => self.workspace.toast("暂时无法打开知识库。"),
                });
            });
        }
    }

    pub(crate) fn open_private(self) {
        let root = private_vault_path();
        let init = || -> Result<bool, String> {
            fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            if fs::read_dir(&root)
                .map_err(|e| e.to_string())?
                .next()
                .is_some()
            {
                return Ok(false);
            }
            vault::atomic_write_new(
                &root.join("欢迎.md"),
                "# 欢迎使用 Lava\n\n这里是应用私有本地库。轻触编辑按钮，写下你的第一篇笔记。\n"
                    .as_bytes(),
                None,
            )
            .map_err(|e| e.to_string())?;
            Ok(true)
        };
        match init() {
            Ok(created) => {
                self.open_vault(root.clone());
                if created
                    && self.root().as_ref() == Some(&root)
                    && let Ok(path) = VaultPath::from_vault_root("/欢迎.md")
                {
                    self.workspace.open_note(path);
                }
            }
            Err(e) => self.workspace.toast(format!("无法创建本地库 · {e}")),
        }
    }
}
