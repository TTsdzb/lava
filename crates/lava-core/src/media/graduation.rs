use super::{
    MediaError, StoredAsset, convert, directory, extension, persist_content_addressed, regular_file,
};
use crate::{
    config::MediaConfig,
    links::{RewriteMap, VaultPath, rewrite_markdown_links, rewrite_vault_links},
    vault::{IgnoreRules, SelfWriteTracker, checked_path, walk_vault},
};
use std::{
    fs, io,
    path::Path,
    time::{Duration, SystemTime},
};

pub const MIN_TMP_AGE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct TmpAssetCandidate {
    pub file_name: String,
    pub vault_path: VaultPath,
}

fn eligible(name: &str) -> bool {
    !name.is_empty()
        && name
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.'))
        && !name.ends_with(".tmp")
        && !name.contains(['\\', ':', '\0'])
}

pub fn list_graduatable_tmp_assets(
    vault_root: &Path,
    now: SystemTime,
    min_age: Duration,
) -> Result<Vec<TmpAssetCandidate>, MediaError> {
    let dir = match directory(vault_root, "assets-tmp", false) {
        Err(MediaError::Io(e)) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let mut result = Vec::new();
    for entry in walk_vault(&dir, &IgnoreRules::default()) {
        let (relative, is_dir) = entry?;
        let file_name = relative.as_str().trim_start_matches('/');
        if is_dir || !eligible(file_name) {
            continue;
        }
        let disk = relative.to_fs_path(&dir);
        let modified = disk.symlink_metadata()?.modified()?;
        if now.duration_since(modified).is_ok_and(|age| age >= min_age) {
            result.push(TmpAssetCandidate {
                file_name: file_name.to_owned(),
                vault_path: VaultPath::from_fs_path(vault_root, &disk)?,
            })
        }
    }
    result.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    Ok(result)
}

#[derive(Debug)]
pub enum GraduationResult {
    WaitingFfmpeg,
    Failed {
        error: MediaError,
    },
    RewriteFailed {
        new_asset: StoredAsset,
        error: MediaError,
    },
    Graduated {
        old_path: VaultPath,
        new_path: VaultPath,
        updated_notes: Vec<VaultPath>,
        rewritten_links: usize,
    },
}

pub fn graduate_tmp_asset(
    vault_root: &Path,
    file_name: &str,
    cfg: &MediaConfig,
    ignore: &IgnoreRules,
    ffmpeg_path: Option<&Path>,
    tracker: Option<&SelfWriteTracker>,
    on_progress: &mut dyn FnMut(f32),
) -> GraduationResult {
    use GraduationResult::*;
    let mut prepare = || {
        if !eligible(file_name) {
            return Err(MediaError::InvalidPath);
        }
        directory(vault_root, "assets-tmp", false)?;
        let old_path = VaultPath::from_vault_root(&format!("/assets-tmp/{file_name}"))?;
        let disk = checked_path(vault_root, &old_path)?;
        if !regular_file(&disk)? {
            return Err(MediaError::InvalidPath);
        }
        let source = fs::read(&disk)?;
        let (output, ext) = convert(
            &source,
            &extension(file_name)?,
            cfg,
            ffmpeg_path,
            on_progress,
        )?;
        let asset = persist_content_addressed(vault_root, "assets", &output, ext, tracker)?;
        Ok((old_path, asset, blake3::hash(&source)))
    };
    let (old_path, new_asset, hash) = match prepare() {
        Ok(pair) => pair,
        Err(MediaError::MissingFfmpeg) => return WaitingFfmpeg,
        Err(error) => return Failed { error },
    };
    let mut map = RewriteMap::new();
    map.insert_file(old_path.clone(), new_asset.vault_path.clone());
    let commit = || {
        let unchanged = || {
            let disk = checked_path(vault_root, &old_path)?;
            if !regular_file(&disk)? || blake3::hash(&fs::read(&disk)?) != hash {
                return Err(MediaError::codec("临时附件已在外部更改"));
            }
            Ok(disk)
        };
        unchanged()?;
        let report = rewrite_vault_links(vault_root, ignore, &map, None, tracker)?;
        fs::remove_file(unchanged()?)?;
        Ok(report)
    };
    match commit() {
        Ok(report) => Graduated {
            old_path,
            new_path: new_asset.vault_path,
            updated_notes: report.updated_paths,
            rewritten_links: report.rewritten_links,
        },
        Err(error) => RewriteFailed { new_asset, error },
    }
}

pub fn rewrite_in_memory_note(
    source: &str,
    note_path: &VaultPath,
    old_asset: &VaultPath,
    new_asset: &VaultPath,
) -> Option<String> {
    let mut map = RewriteMap::new();
    map.insert_file(old_asset.clone(), new_asset.clone());
    let result = rewrite_markdown_links(note_path, None, source, &map);
    (result.rewrites > 0).then_some(result.content)
}
