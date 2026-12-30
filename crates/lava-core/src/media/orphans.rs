use super::MediaError;
use crate::{
    links::{LinkTarget, VaultPath, extract_links},
    vault::{IgnoreRules, walk_vault},
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Clone, Debug, PartialEq)]
pub struct OrphanAsset {
    pub path: VaultPath,
    pub disk_path: PathBuf,
    pub size_bytes: u64,
    pub modified: Option<SystemTime>,
    pub recent_sync_protected: bool,
}

pub fn scan_orphan_assets(
    vault_root: &Path,
    ignore: &IgnoreRules,
    dirty_tabs: &[(VaultPath, String)],
    now: SystemTime,
) -> Result<Vec<OrphanAsset>, MediaError> {
    let mut overrides: HashMap<_, _> = dirty_tabs.iter().map(|(p, s)| (p, s.as_str())).collect();
    let mut referenced = HashSet::new();
    let mut record = |note: &VaultPath, source: &str| {
        for link in extract_links(note, source) {
            if let LinkTarget::Vault { path, .. } = link.target {
                referenced.insert(path);
            }
        }
    };
    let mut assets = Vec::new();
    for entry in walk_vault(vault_root, ignore) {
        let (path, dir) = entry?;
        if dir {
            continue;
        }
        let disk_path = path.to_fs_path(vault_root);
        if path.is_note() {
            if let Some(text) = overrides.remove(&path) {
                record(&path, text)
            } else {
                record(&path, &fs::read_to_string(&disk_path)?)
            }
        }
        let name = path.as_str();
        if (name.starts_with("/assets/") || name.starts_with("/assets-tmp/"))
            && !name.split('/').any(|p| p.starts_with('.'))
            && !name.ends_with(".tmp")
        {
            let metadata = disk_path.symlink_metadata()?;
            if !metadata.is_file() {
                continue;
            }
            let modified = metadata.modified().ok();
            let recent_sync_protected = modified
                .and_then(|t| now.duration_since(t).ok())
                .is_none_or(|age| age < Duration::from_secs(86400));
            assets.push(OrphanAsset {
                path,
                disk_path,
                size_bytes: metadata.len(),
                modified,
                recent_sync_protected,
            });
        }
    }
    for (path, text) in overrides {
        record(path, text)
    }
    assets.retain(|a| !referenced.contains(&a.path));
    assets.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(assets)
}

pub fn modified_label(time: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(time)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}
