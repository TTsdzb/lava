use super::*;
use lava_core::vault::checked_path;

impl MediaStore {
    fn dirty_tabs(self) -> Vec<(VaultPath, String)> {
        self.vault
            .workspace()
            .tabs()
            .into_iter()
            .filter(|t| t.dirty)
            .map(|t| (t.path, t.buffer_source.to_string()))
            .collect()
    }
    async fn scan(self) -> Result<Vec<OrphanAsset>, String> {
        let root = self.vault.root().ok_or("请先打开知识库。")?;
        let dirty = self.dirty_tabs();
        let rules = self.vault.ignore();
        blocking(move || media::scan_orphan_assets(&root, &rules, &dirty, SystemTime::now()))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }
    pub fn open_orphan_scanner(self) {
        let state = self.state;
        state.orphan_open.set(true);
        if state.orphan_scanning.get() {
            return;
        }
        state.orphan_scanning.set(true);
        state.orphans.set(vec![]);
        self.task(async move |g| {
            let result = self.scan().await;
            if !self.current(g) {
                return;
            }
            state.orphan_scanning.set(false);
            match result {
                Ok(assets) => state.orphans.set(
                    assets
                        .into_iter()
                        .map(|asset| OrphanSelection {
                            selected: !asset.recent_sync_protected,
                            asset,
                        })
                        .collect(),
                ),
                Err(e) => {
                    state.orphan_open.set(false);
                    self.vault.workspace().toast(format!("扫描失败 · {e}"))
                }
            }
        })
    }
    pub(crate) fn delete_selected(self) {
        let trash = os() != nsh_core::platform::Os::Android;
        let state = self.state;
        if state.orphan_scanning.get() || state.busy.get() {
            return;
        }
        let Some(root) = self.vault.root() else {
            return;
        };
        let selected = state.orphans.with(|items| {
            items
                .iter()
                .filter(|i| i.selected)
                .map(|i| i.asset.clone())
                .collect::<Vec<_>>()
        });
        if selected.is_empty() {
            return;
        }
        state.orphan_scanning.set(true);
        self.task(async move |g| {
            // References and files may have changed while the dialog was open.
            let fresh = self.scan().await;
            if !self.current(g) {
                return;
            }
            let ws = self.vault.workspace();
            let mut count = 0;
            let result = async {
                let fresh = fresh?;
                for asset in selected {
                    if !self.current(g) {
                        return Ok(());
                    }
                    if !fresh.iter().any(|a| {
                        a.path == asset.path
                            && a.size_bytes == asset.size_bytes
                            && a.modified == asset.modified
                    }) {
                        continue;
                    }
                    let disk = checked_path(&root, &asset.path).map_err(|e| e.to_string())?;
                    if !disk.is_file() {
                        continue;
                    }
                    platform::trash_or_delete_path(disk, trash).await?;
                    count += 1;
                }
                Ok::<_, String>(())
            }
            .await;
            if !self.current(g) {
                return;
            }
            state.orphan_scanning.set(false);
            state.orphan_open.set(false);
            state.orphans.set(vec![]);
            self.vault.refresh();
            match result {
                Ok(()) => ws.toast(format!("已清理 {count} 项孤立附件。")),
                Err(e) => ws.toast(format!("清理失败 · {e}")),
            }
        })
    }
}
