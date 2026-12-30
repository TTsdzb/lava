use super::{LinkTarget, VaultPath, extract_links};
use crate::vault::{IgnoreRules, SelfWriteTracker, VaultIoError, atomic_write, walk_vault};
use std::{collections::HashMap, fs, io, path::Path};

#[derive(Debug, Default, Clone)]
pub struct RewriteMap {
    files: HashMap<VaultPath, VaultPath>,
    directories: HashMap<VaultPath, VaultPath>,
}
impl RewriteMap {
    pub fn new() -> Self {
        Self::default()
    }
    /// Includes exact assets-tmp to assets graduation, even across formats.
    pub fn insert_file(&mut self, from: VaultPath, to: VaultPath) {
        self.files.insert(from, to);
    }
    pub fn insert_directory(&mut self, from: VaultPath, to: VaultPath) {
        self.directories.insert(from, to);
    }
    pub fn remap(&self, path: &VaultPath) -> Option<VaultPath> {
        self.files.get(path).cloned().or_else(|| {
            self.directories
                .iter()
                .filter_map(|(from, to)| Some((from.as_str().len(), path.rebase(from, to)?)))
                .max_by_key(|(len, _)| *len)
                .map(|(_, p)| p)
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct RewriteResult {
    pub content: String,
    pub rewrites: usize,
}
pub fn rewrite_markdown_links(
    note_path: &VaultPath,
    old_note_path_if_moved: Option<&VaultPath>,
    md: &str,
    map: &RewriteMap,
) -> RewriteResult {
    let mut result = RewriteResult {
        content: md.into(),
        rewrites: 0,
    };
    for link in extract_links(old_note_path_if_moved.unwrap_or(note_path), md)
        .into_iter()
        .rev()
    {
        let LinkTarget::Vault { path, .. } = link.target else {
            continue;
        };
        let mapped = map.remap(&path);
        let normalize = old_note_path_if_moved.is_some() && !link.raw_dest.starts_with(['/', '\\']);
        if mapped.is_none() && !normalize {
            continue;
        }
        let mut replacement = mapped.unwrap_or(path).to_markdown_link();
        if let Some(i) = link.raw_dest.find('#') {
            replacement.push_str(&link.raw_dest[i..]);
        }
        if replacement != link.raw_dest {
            result
                .content
                .replace_range(link.dest_byte_range, &replacement);
            result.rewrites += 1;
        }
    }
    result
}

#[derive(Debug, Default)]
pub struct RewriteReport {
    pub updated_notes: usize,
    pub updated_paths: Vec<VaultPath>,
    pub rewritten_links: usize,
}

pub fn rewrite_vault_links(
    root: &Path,
    ignore: &IgnoreRules,
    map: &RewriteMap,
    moved_self: Option<(&VaultPath, &VaultPath)>,
    tracker: Option<&SelfWriteTracker>,
) -> Result<RewriteReport, VaultIoError> {
    // Finish parsing before committing any edit. Keep originals only for changed
    // files and refuse to overwrite changes made during the scan.
    let mut pending = Vec::new();
    for entry in walk_vault(root, ignore) {
        let (path, dir) = entry?;
        if dir || !path.is_note() {
            continue;
        }
        let disk = path.to_fs_path(root);
        let md = fs::read_to_string(&disk).map_err(|e| VaultIoError::new(&disk, e))?;
        let old = moved_self.and_then(|(old, new)| path.rebase(new, old));
        let result = rewrite_markdown_links(&path, old.as_ref(), &md, map);
        if result.rewrites > 0 {
            pending.push((disk, md, result, path));
        }
    }
    let mut report = RewriteReport::default();
    for (i, (disk, original, result, path)) in pending.iter().enumerate() {
        let commit = if fs::read(disk).is_ok_and(|b| b == original.as_bytes()) {
            atomic_write(disk, result.content.as_bytes(), tracker)
        } else {
            Err(VaultIoError::invalid(disk, "文件已在外部更改"))
        };
        if let Err(err) = commit {
            let mut failed = Vec::new();
            for (file, before, after, _) in pending[..i].iter().rev() {
                if !fs::read(file).is_ok_and(|b| b == after.content.as_bytes())
                    || atomic_write(file, before.as_bytes(), tracker).is_err()
                {
                    failed.push(file.display().to_string());
                }
            }
            if !failed.is_empty() {
                return Err(VaultIoError::new(
                    disk,
                    io::Error::other(format!("{err}，未能恢复 {}", failed.join(", "))),
                ));
            }
            return Err(err);
        }
        report.updated_notes += 1;
        report.updated_paths.push(path.clone());
        report.rewritten_links += result.rewrites;
    }
    Ok(report)
}
