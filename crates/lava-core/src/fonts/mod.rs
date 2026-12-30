use crate::vault::{VaultIoError, atomic_write};
use std::{
    collections::HashSet,
    fs,
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
};
use thiserror::Error;

pub const MAPLE_MONO_DOWNLOAD_URL: &str = "https://github.com/subframe7536/maple-font/releases/latest/download/MapleMono-NF-CN-unhinted.zip";
pub const FAMILY: &str = "Maple Mono NF CN";
pub const CACHE_SUBDIR: &str = "fonts/MapleMono-NF-CN";
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontStatus {
    SystemInstalled(String),
    CachedLocal(Vec<PathBuf>),
    CustomPath(PathBuf),
    Missing,
}
#[derive(Debug, Error)]
pub enum FontError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Write(#[from] VaultIoError),
    #[error("字体压缩包包含不安全或重复的路径")]
    UnsafePath,
    #[error("字体文件过大")]
    TooLarge,
    #[error("没有找到字体文件")]
    Empty,
}

fn is_font(p: &Path) -> bool {
    p.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
}
pub struct FontManager;
impl FontManager {
    /// A mobile picker can return bytes without a persistent filesystem path.
    pub fn persist_custom_font(dir: &Path, bytes: &[u8]) -> Result<PathBuf, FontError> {
        let hash = blake3::hash(bytes).to_hex();
        let path = dir.join(format!("{}.ttf", &hash[..16]));
        atomic_write(&path, bytes, None)?;
        Ok(path)
    }
    pub fn detect_maple_mono(custom_path: Option<&Path>, cache_dir: Option<&Path>) -> FontStatus {
        if let Some(p) = custom_path
            && p.is_file()
            && fs::File::open(p).is_ok()
        {
            return FontStatus::CustomPath(p.into());
        }
        if let Some(dir) = cache_dir
            && let Ok(entries) = fs::read_dir(dir.join(CACHE_SUBDIR))
        {
            let mut files: Vec<_> = entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .map(|e| e.path())
                .filter(|p| is_font(p))
                .collect();
            if !files.is_empty() {
                files.sort();
                return FontStatus::CachedLocal(files);
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            let needle = FAMILY.to_ascii_lowercase();
            if let Some((name, _)) = db
                .faces()
                .flat_map(|face| &face.families)
                .find(|(name, _)| name.to_ascii_lowercase().contains(&needle))
            {
                return FontStatus::SystemInstalled(name.clone());
            }
        }
        FontStatus::Missing
    }
    pub fn read_font_files(paths: &[PathBuf]) -> Result<Vec<Vec<u8>>, FontError> {
        Ok(paths.iter().map(fs::read).collect::<io::Result<_>>()?)
    }
    pub fn extract_font_zip(bytes: &[u8], dest_dir: &Path) -> Result<Vec<PathBuf>, FontError> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
        let mut files = vec![];
        let mut seen = HashSet::new();
        let mut budget = 512 * 1024 * 1024u64;
        // Validate every entry before committing anything, including non-font entries.
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            let name = entry.name()?;
            if entry.is_symlink()
                || entry.enclosed_name().is_none()
                || name.starts_with(['\\', '/'])
                || name.contains([':', '\0'])
                || name.split(['\\', '/']).any(|p| p == "..")
            {
                return Err(FontError::UnsafePath);
            }
            let leaf = name.rsplit(['\\', '/']).next().unwrap_or_default();
            if !entry.is_file() || !is_font(Path::new(leaf)) {
                continue;
            }
            if !seen.insert(leaf.to_lowercase()) {
                return Err(FontError::UnsafePath);
            }
            budget = budget
                .checked_sub(entry.size())
                .ok_or(FontError::TooLarge)?;
            files.push((i, dest_dir.join(leaf)));
        }
        if files.is_empty() {
            return Err(FontError::Empty);
        }
        let mut paths = vec![];
        for (index, path) in files {
            let entry = archive.by_index(index)?;
            let expected = entry.size();
            let mut buf = Vec::new();
            entry.take(expected + 1).read_to_end(&mut buf)?;
            if buf.len() as u64 != expected {
                return Err(FontError::TooLarge);
            }
            atomic_write(&path, &buf, None)?;
            paths.push(path);
        }
        Ok(paths)
    }
}
