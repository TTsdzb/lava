use super::{ConflictInfo, IgnoreRules, VaultIoError, parse_syncthing_conflict};
use crate::links::VaultPath;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum VaultNodeKind {
    Directory,
    Note,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultNode {
    pub path: VaultPath,
    pub name: String,
    pub kind: VaultNodeKind,
    pub children: Vec<VaultNode>,
    pub has_conflict: bool,
    pub asset_count: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VaultTree {
    pub root_name: String,
    pub nodes: Vec<VaultNode>,
    pub note_count: usize,
    pub asset_count: usize,
    pub asset_paths: Vec<VaultPath>,
    pub pending_assets_tmp_count: usize,
    pub pending_asset_paths: Vec<VaultPath>,
    pub conflicts: Vec<ConflictInfo>,
}

// Share traversal with refactoring. Never follow links, including directory aliases.
pub(crate) fn walk_vault<'a>(
    root: &'a Path,
    ignore: &'a IgnoreRules,
) -> impl Iterator<Item = Result<(VaultPath, bool), VaultIoError>> + 'a {
    WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(move |entry| {
            let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
            !entry.path_is_symlink()
                && (entry.file_type().is_dir() || entry.file_type().is_file())
                && !ignore.should_ignore(&rel.to_string_lossy())
        })
        .map(move |entry| {
            let entry = entry.map_err(|e| {
                let path = e.path().unwrap_or(root).to_owned();
                VaultIoError::new(&path, e.into())
            })?;
            let path = VaultPath::from_fs_path(root, entry.path())
                .map_err(|e| VaultIoError::invalid(entry.path(), &e.to_string()))?;
            if path.to_fs_path(root) != entry.path() {
                return Err(VaultIoError::invalid(entry.path(), "无效文件名"));
            }
            Ok((path, entry.file_type().is_dir()))
        })
}

pub fn scan_vault_tree(
    root: &Path,
    ignore: &IgnoreRules,
    sort_order: &str,
) -> Result<VaultTree, VaultIoError> {
    if !root.is_dir() {
        return Err(VaultIoError::invalid(root, "知识库必须是目录"));
    }
    let mut tree = VaultTree {
        root_name: root
            .file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy()
            .into_owned(),
        ..Default::default()
    };
    let mut nodes = Vec::new();
    for entry in walk_vault(root, ignore) {
        let (path, dir) = entry?;
        let name = path.as_str();
        let pending = name.starts_with("/assets-tmp/");
        if !dir {
            if pending && !name.split('/').any(|p| p.starts_with('.')) && !name.ends_with(".tmp") {
                tree.pending_asset_paths.push(path.clone());
                tree.pending_assets_tmp_count += 1;
            }
            if let Some(conflict) = parse_syncthing_conflict(name) {
                tree.conflicts.push(conflict);
                continue;
            }
            if name.starts_with("/assets/") {
                tree.asset_count += 1;
                tree.asset_paths.push(path.clone());
            }
        }
        if pending || name == "/assets-tmp" || name.starts_with("/assets/") {
            continue;
        }
        let kind = if dir {
            VaultNodeKind::Directory
        } else if path.is_note() {
            tree.note_count += 1;
            VaultNodeKind::Note
        } else {
            continue;
        };
        nodes.push((path, kind));
    }
    tree.conflicts
        .sort_by(|a, b| a.conflict_path.cmp(&b.conflict_path));
    let conflicts: HashSet<_> = tree
        .conflicts
        .iter()
        .map(|info| info.base_path.as_str())
        .collect();
    // WalkDir yields parents first. Assemble children bottom-up in a single pass.
    let mut groups: HashMap<VaultPath, Vec<VaultNode>> = HashMap::new();
    let sort = |rows: &mut Vec<VaultNode>| {
        rows.sort_by(|a, b| {
            a.kind.cmp(&b.kind).then_with(|| {
                let order = a.name.cmp(&b.name);
                if sort_order == "name_desc" {
                    order.reverse()
                } else {
                    order
                }
            })
        })
    };
    for (path, kind) in nodes.into_iter().rev() {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(VaultIoError::invalid(&path.to_fs_path(root), "无效文件名"));
        };
        let mut children = groups.remove(&path).unwrap_or_default();
        sort(&mut children);
        groups.entry(parent).or_default().push(VaultNode {
            children,
            kind,
            name: name.into(),
            has_conflict: conflicts.contains(path.as_str()),
            asset_count: (path.as_str() == "/assets").then_some(tree.asset_count),
            path,
        });
    }
    tree.nodes = groups.remove(&VaultPath::root()).unwrap_or_default();
    sort(&mut tree.nodes);
    Ok(tree)
}
