use super::{IgnoreRules, SelfWriteTracker, VaultIoError, atomic_write, parse_syncthing_conflict};
use crate::{
    config::VaultConfig,
    links::{RewriteMap, VaultPath, rewrite_vault_links},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Resolve an existing path without letting a symlink redirect reads, writes or deletes.
pub fn checked_path(root: &Path, path: &VaultPath) -> Result<PathBuf, VaultIoError> {
    let mut disk = root.to_owned();
    for part in path.as_str().split('/').filter(|p| !p.is_empty()) {
        disk.push(part);
        let meta = fs::symlink_metadata(&disk).map_err(|e| VaultIoError::new(&disk, e))?;
        if meta.is_symlink() {
            return Err(VaultIoError::invalid(&disk, "不能访问符号链接"));
        }
    }
    Ok(disk)
}

fn destination(
    root: &Path,
    path: &VaultPath,
    ignore: &IgnoreRules,
) -> Result<PathBuf, VaultIoError> {
    let disk = path.to_fs_path(root);
    let parent = path
        .parent()
        .ok_or_else(|| VaultIoError::invalid(root, "不能修改库根目录"))?;
    checked_path(root, &parent)?;
    if ignore.should_ignore(path.as_str()) || parse_syncthing_conflict(path.as_str()).is_some() {
        return Err(VaultIoError::invalid(&disk, "保留或忽略的路径"));
    }
    match fs::symlink_metadata(&disk) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(disk),
        Err(e) => Err(VaultIoError::new(&disk, e)),
        Ok(_) => Err(VaultIoError::new(
            &disk,
            io::Error::new(io::ErrorKind::AlreadyExists, "已存在同名文件或目录"),
        )),
    }
}

fn child(root: &Path, dir: &VaultPath, name: &str) -> Result<VaultPath, VaultIoError> {
    let name = name.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() || name.contains(['/', '\\']) {
        return Err(VaultIoError::invalid(root, "名称无效"));
    }
    VaultPath::from_vault_root(&format!("{}/{name}", dir.as_str()))
        .map_err(|e| VaultIoError::invalid(root, &e.to_string()))
}

pub fn create_note(
    root: &Path,
    dir: &VaultPath,
    title: &str,
    cfg: &VaultConfig,
    tracker: Option<&SelfWriteTracker>,
) -> Result<VaultPath, VaultIoError> {
    let title = title.trim();
    let title = title.strip_suffix(".md").unwrap_or(title).trim();
    if title.trim_matches('.').is_empty() || title.contains(['\r', '\n']) {
        return Err(VaultIoError::invalid(root, "标题无效"));
    }
    let filename = title.replace(|c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c), "_");
    let path = child(root, dir, &format!("{filename}.md"))?;
    let disk = destination(root, &path, &IgnoreRules::new(&cfg.vault.ignore_patterns))?;
    let mut md = String::new();
    if cfg.frontmatter.auto_create_on_new_note {
        md = format!(
            "---\ndate: {}\n---\n\n",
            chrono::Local::now().format("%Y-%m-%dT%H:%M:%S")
        );
    }
    md.push_str(&format!("# {title}\n"));
    atomic_write(&disk, md.as_bytes(), tracker)?;
    Ok(path)
}

pub fn create_folder(
    root: &Path,
    parent: &VaultPath,
    name: &str,
) -> Result<VaultPath, VaultIoError> {
    let path = child(root, parent, name)?;
    let disk = destination(root, &path, &IgnoreRules::default())?;
    fs::create_dir(&disk).map_err(|e| VaultIoError::new(&disk, e))?;
    Ok(path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveReport {
    pub old_path: VaultPath,
    pub new_path: VaultPath,
    pub updated_notes: usize,
    pub rewritten_links: usize,
}

pub fn rename_or_move_path(
    root: &Path,
    old: &VaultPath,
    new: &VaultPath,
    ignore: &IgnoreRules,
    tracker: Option<&SelfWriteTracker>,
) -> Result<MoveReport, VaultIoError> {
    if old.parent().is_none()
        || ignore.should_ignore(old.as_str())
        || new.rebase(old, new).is_some()
    {
        return Err(VaultIoError::invalid(root, "无效的移动路径"));
    }
    let src = checked_path(root, old)?;
    let dst = destination(root, new, ignore)?;
    let mut map = RewriteMap::default();
    if src.is_dir() {
        map.insert_directory(old.clone(), new.clone());
    } else {
        if old.is_note() && !new.is_note() {
            return Err(VaultIoError::invalid(&dst, "请保留 .md 扩展名"));
        }
        map.insert_file(old.clone(), new.clone());
    }
    fs::rename(&src, &dst).map_err(|e| VaultIoError::new(&src, e))?;
    match rewrite_vault_links(root, ignore, &map, Some((old, new)), tracker) {
        Ok(report) => Ok(MoveReport {
            old_path: old.clone(),
            new_path: new.clone(),
            updated_notes: report.updated_notes,
            rewritten_links: report.rewritten_links,
        }),
        Err(err) => {
            fs::rename(&dst, &src).map_err(|e| {
                VaultIoError::new(&dst, io::Error::other(format!("{err}，移动回滚失败 {e}")))
            })?;
            Err(err)
        }
    }
}
