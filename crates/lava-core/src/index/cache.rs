use super::{IndexedNote, VaultIndex, VaultPath};
use crate::vault::{
    IgnoreRules, VaultIoError, atomic_write, checked_path, parse_syncthing_conflict, walk_vault,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const MAGIC: &[u8] = b"LAVAIDX1\n";

/// A stable device-local identifier shared by the index and workspace session.
pub fn vault_key(root: &Path) -> String {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_owned());
    let id = blake3::hash(canonical.as_os_str().as_encoded_bytes()).to_hex();
    id[..16].to_owned()
}

pub fn index_cache_path(root: &Path, cache_dir: &Path) -> PathBuf {
    cache_dir
        .join("index")
        .join(format!("{}.bin", vault_key(root)))
}
pub(super) fn timestamp(time: Option<SystemTime>) -> (i64, u32) {
    time.map_or((0, 0), |t| {
        let dt = chrono::DateTime::<chrono::Utc>::from(t);
        (dt.timestamp(), dt.timestamp_subsec_nanos())
    })
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct VaultReconcileDiff {
    pub changed_notes: Vec<VaultPath>,
    pub removed_notes: Vec<VaultPath>,
}
pub fn reconcile_vault(
    root: &Path,
    ignore: &IgnoreRules,
    index: &VaultIndex,
) -> Result<VaultReconcileDiff, VaultIoError> {
    let mut remaining = index
        .notes
        .keys()
        .collect::<std::collections::BTreeSet<_>>();
    let mut diff = VaultReconcileDiff::default();
    for entry in walk_vault(root, ignore) {
        let (path, dir) = entry?;
        if dir
            || !path.is_note()
            || path.as_str().starts_with("/assets/")
            || path.as_str().starts_with("/assets-tmp/")
            || parse_syncthing_conflict(path.as_str()).is_some()
        {
            continue;
        }
        remaining.remove(&path);
        let disk = path.to_fs_path(root);
        let meta = fs::metadata(&disk).map_err(|e| VaultIoError::new(&disk, e))?;
        if index.notes.get(&path).is_none_or(|note| {
            note.size_bytes != meta.len()
                || (note.mtime_secs, note.mtime_nanos) != timestamp(meta.modified().ok())
        }) {
            diff.changed_notes.push(path);
        }
    }
    diff.removed_notes = remaining.into_iter().cloned().collect();
    diff.changed_notes.sort();
    Ok(diff)
}
impl VaultIndex {
    pub fn load_or_build(
        root: &Path,
        ignore: &IgnoreRules,
        cache_dir: &Path,
    ) -> Result<Self, VaultIoError> {
        let file = index_cache_path(root, cache_dir);
        let notes = fs::read(&file)
            .ok()
            .and_then(|b| {
                serde_json::from_slice::<BTreeMap<VaultPath, IndexedNote>>(b.strip_prefix(MAGIC)?)
                    .ok()
            })
            .unwrap_or_default();
        let mut index = Self::default();
        for (path, note) in notes {
            if path == note.path && note.size_bytes == note.content.len() as u64 {
                index.insert(note)
            }
        }
        index.refresh(root, ignore)?;
        index.save_cache(root, cache_dir)?;
        Ok(index)
    }
    pub fn save_cache(&self, root: &Path, cache_dir: &Path) -> Result<(), VaultIoError> {
        let file = index_cache_path(root, cache_dir);
        let mut data = MAGIC.to_vec();
        serde_json::to_writer(&mut data, &self.notes)
            .map_err(|e| VaultIoError::invalid(&file, &e.to_string()))?;
        atomic_write(&file, &data, None)?;
        Ok(())
    }
    pub fn refresh(
        &mut self,
        root: &Path,
        ignore: &IgnoreRules,
    ) -> Result<VaultReconcileDiff, VaultIoError> {
        let diff = reconcile_vault(root, ignore, self)?;
        for p in &diff.removed_notes {
            self.remove_note(p)
        }
        for p in &diff.changed_notes {
            self.read_note(root, p)?;
        }
        Ok(diff)
    }
    pub fn read_note(&mut self, root: &Path, path: &VaultPath) -> Result<(), VaultIoError> {
        let file = checked_path(root, path)?;
        let mut handle = fs::File::open(&file).map_err(|e| VaultIoError::new(&file, e))?;
        let mtime = handle.metadata().and_then(|m| m.modified()).ok();
        let mut content = String::new();
        use std::io::Read;
        match handle.read_to_string(&mut content) {
            Ok(_) => self.upsert_note(path.clone(), content, mtime),
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => self.remove_note(path),
            Err(e) => return Err(VaultIoError::new(&file, e)),
        }
        Ok(())
    }
}
