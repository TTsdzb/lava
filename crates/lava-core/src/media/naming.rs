use super::MediaError;
use crate::{
    links::VaultPath,
    vault::{SelfWriteTracker, atomic_write_new},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum MediaKind {
    StaticImage,
    Svg,
    AnimatedImage,
    Video,
    Audio,
}

pub fn classify_media(ext: &str, bytes: &[u8]) -> Option<MediaKind> {
    use MediaKind::*;
    Some(
        match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "svg" => Svg,
            "gif" if animated_gif(bytes).unwrap_or(false) => AnimatedImage,
            "png" | "apng" if animated_png(bytes).unwrap_or(false) => AnimatedImage,
            "webp" if animated_webp(bytes).unwrap_or(false) => AnimatedImage,
            "gif" | "png" | "apng" | "webp" | "jpg" | "jpeg" | "bmp" | "tiff" | "tif" | "avif" => {
                StaticImage
            }
            "mp4" | "mov" | "mkv" | "webm" | "m4v" | "avi" => Video,
            "m4a" | "mp3" | "wav" | "flac" | "ogg" | "opus" | "aac" => Audio,
            _ => return None,
        },
    )
}

// Walk container boundaries so a marker inside compressed pixels is never a frame.
fn animated_gif(data: &[u8]) -> Option<bool> {
    fn palette(flags: u8) -> usize {
        if flags & 128 == 0 {
            0
        } else {
            6 << (flags & 7)
        }
    }
    if !matches!(data.get(..6)?, b"GIF87a" | b"GIF89a") {
        return None;
    }
    let mut rest = data.get(13 + palette(*data.get(10)?)..)?;
    let mut seen = false;
    loop {
        rest = match rest.first()? {
            0x21 => rest.get(2..)?,
            0x2c => {
                let blocks = rest.get(11 + palette(*rest.get(9)?)..)?;
                if seen {
                    return Some(true);
                }
                seen = true;
                blocks
            }
            _ => return Some(false),
        };
        loop {
            let len = *rest.first()? as usize;
            rest = rest.get(len + 1..)?;
            if len == 0 {
                break;
            }
        }
    }
}
fn animated_png(data: &[u8]) -> Option<bool> {
    let mut rest = data.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    loop {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        match rest.get(4..8)? {
            b"acTL" if len == 8 => {
                return Some(u32::from_be_bytes(rest.get(8..12)?.try_into().ok()?) > 1);
            }
            b"IDAT" | b"IEND" => return Some(false),
            _ => rest = rest.get(12usize.checked_add(len)?..)?,
        }
    }
}
fn animated_webp(data: &[u8]) -> Option<bool> {
    let mut rest = data
        .strip_prefix(b"RIFF")?
        .get(4..)?
        .strip_prefix(b"WEBP")?;
    loop {
        let len = u32::from_le_bytes(rest.get(4..8)?.try_into().ok()?) as usize;
        let next = rest.get((8 + len % 2).checked_add(len)?..)?;
        if rest.starts_with(b"ANIM") && len == 6 {
            return Some(true);
        }
        rest = next;
    }
}

#[derive(Clone, Debug)]
pub struct StoredAsset {
    pub vault_path: VaultPath,
    pub disk_path: PathBuf,
    pub deduplicated: bool,
    pub size_bytes: u64,
}

pub(super) fn directory(root: &Path, name: &str, create: bool) -> Result<PathBuf, MediaError> {
    if create {
        fs::create_dir_all(root)?;
    }
    if !root.symlink_metadata()?.is_dir() {
        return Err(MediaError::InvalidPath);
    }
    let path = root.join(name);
    if create
        && let Err(e) = fs::create_dir(&path)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e.into());
    }
    if !path.symlink_metadata()?.is_dir() {
        return Err(MediaError::InvalidPath);
    }
    Ok(path)
}
pub(super) fn regular_file(path: &Path) -> Result<bool, MediaError> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(MediaError::InvalidPath),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub fn persist_content_addressed(
    vault_root: &Path,
    subdir: &str,
    bytes: &[u8],
    ext: &str,
    tracker: Option<&SelfWriteTracker>,
) -> Result<StoredAsset, MediaError> {
    if !matches!(subdir, "assets" | "assets-tmp")
        || ext.is_empty()
        || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(MediaError::InvalidPath);
    }
    let hash = blake3::hash(bytes);
    let hex = hash.to_hex();
    let dir = directory(vault_root, subdir, true)?;
    for n in [16, 24, 64] {
        let disk_path = dir.join(format!("{}.{}", &hex[..n], ext.to_ascii_lowercase()));
        let vault_path = VaultPath::from_fs_path(vault_root, &disk_path)?;
        let deduplicated = if regular_file(&disk_path)? {
            true
        } else {
            match atomic_write_new(&disk_path, bytes, tracker) {
                Ok(_) => false,
                Err(e)
                    if e.source.kind() == io::ErrorKind::AlreadyExists
                        && regular_file(&disk_path)? =>
                {
                    true
                }
                Err(e) => return Err(e.into()),
            }
        };
        if deduplicated
            && (disk_path.metadata()?.len() != bytes.len() as u64
                || blake3::hash(&fs::read(&disk_path)?) != hash)
        {
            continue;
        }
        return Ok(StoredAsset {
            vault_path,
            disk_path,
            deduplicated,
            size_bytes: bytes.len() as u64,
        });
    }
    Err(MediaError::Collision)
}
