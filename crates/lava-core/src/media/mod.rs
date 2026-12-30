//! Vault-local media storage and desktop conversion. Android never runs an encoder.
pub mod avif_fallback;
mod naming;
mod orphans;
pub use avif_fallback::decode_avif_to_cached_png;
pub use naming::*;
pub use orphans::*;

#[cfg(not(target_os = "android"))]
pub mod ffmpeg;
#[cfg(not(target_os = "android"))]
pub mod graduation;
#[cfg(not(target_os = "android"))]
mod transcode;
#[cfg(not(target_os = "android"))]
pub use {ffmpeg::*, graduation::*};

use crate::{
    config::MediaConfig,
    links::VaultPathError,
    vault::{SelfWriteTracker, VaultIoError},
};
use std::{fs, io, path::Path};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Vault(#[from] VaultIoError),
    #[error(transparent)]
    Path(#[from] VaultPathError),
    #[error(transparent)]
    Image(#[from] image::ImageError),
    #[error("不支持的媒体格式")]
    Unsupported,
    #[error("媒体路径无效或包含符号链接")]
    InvalidPath,
    #[error("附件哈希冲突")]
    Collision,
    #[error("媒体处理失败 · {0}")]
    Codec(String),
    #[error("未检测到 ffmpeg")]
    MissingFfmpeg,
}
impl MediaError {
    fn codec(error: impl std::fmt::Display) -> Self {
        Self::Codec(error.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestTarget {
    DesktopCompress,
    MobileTmp,
}
impl IngestTarget {
    pub const fn platform_default() -> Self {
        if cfg!(target_os = "android") {
            Self::MobileTmp
        } else {
            Self::DesktopCompress
        }
    }
}
#[derive(Debug)]
pub struct IngestResult {
    pub asset: StoredAsset,
    pub markdown_embed: String,
    pub missing_ffmpeg: bool,
}

fn extension(name: &str) -> Result<String, MediaError> {
    Path::new(name)
        .extension()
        .and_then(|x| x.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or(MediaError::Unsupported)
}

pub fn ingest_media_file(
    vault_root: &Path,
    path: &Path,
    target: IngestTarget,
    cfg: &MediaConfig,
    ffmpeg_path: Option<&Path>,
    tracker: Option<&SelfWriteTracker>,
) -> Result<IngestResult, MediaError> {
    let name = path
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or(MediaError::InvalidPath)?;
    if !regular_file(path)? {
        return Err(MediaError::InvalidPath);
    }
    ingest_media_bytes(
        vault_root,
        &fs::read(path)?,
        name,
        target,
        cfg,
        ffmpeg_path,
        tracker,
    )
}

pub fn ingest_media_bytes(
    vault_root: &Path,
    bytes: &[u8],
    file_name: &str,
    target: IngestTarget,
    cfg: &MediaConfig,
    ffmpeg_path: Option<&Path>,
    tracker: Option<&SelfWriteTracker>,
) -> Result<IngestResult, MediaError> {
    let ext = extension(file_name)?;
    let kind = classify_media(&ext, bytes).ok_or(MediaError::Unsupported)?;
    let save = |dir| persist_content_addressed(vault_root, dir, bytes, &ext, tracker);
    let (asset, missing_ffmpeg) = match (kind, target) {
        (MediaKind::Svg, _) => (save("assets")?, false),
        (_, IngestTarget::MobileTmp) => (save("assets-tmp")?, false),
        (_, IngestTarget::DesktopCompress) => {
            #[cfg(target_os = "android")]
            {
                let _ = (cfg, ffmpeg_path);
                return Err(MediaError::Unsupported);
            }
            #[cfg(not(target_os = "android"))]
            match convert(bytes, &ext, cfg, ffmpeg_path, &mut |_| {}) {
                Ok((data, out)) => (
                    persist_content_addressed(vault_root, "assets", &data, out, tracker)?,
                    false,
                ),
                Err(MediaError::MissingFfmpeg) => (save("assets")?, true),
                Err(e) => return Err(e),
            }
        }
    };
    let alt = Path::new(file_name)
        .file_stem()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace(['\n', '\r', '|'], " ");
    Ok(IngestResult {
        markdown_embed: format!("![{alt}]({})", asset.vault_path.to_markdown_link()),
        asset,
        missing_ffmpeg,
    })
}

#[cfg(not(target_os = "android"))]
fn convert<'a>(
    bytes: &'a [u8],
    ext: &str,
    cfg: &MediaConfig,
    ffmpeg_path: Option<&Path>,
    progress: &mut dyn FnMut(f32),
) -> Result<(std::borrow::Cow<'a, [u8]>, &'static str), MediaError> {
    use MediaKind::*;
    use std::io::Write;
    match classify_media(ext, bytes).ok_or(MediaError::Unsupported)? {
        Svg => Ok((bytes.into(), "svg")),
        StaticImage => transcode::still(bytes, ext, cfg),
        AnimatedImage if ext == "webp" => Ok((bytes.into(), "webp")),
        AnimatedImage => Ok((transcode::animated(bytes, ext, cfg)?.into(), "webp")),
        kind @ (Video | Audio) => {
            let exe = resolve_ffmpeg_path(ffmpeg_path).ok_or(MediaError::MissingFfmpeg)?;
            let mut input = tempfile::Builder::new()
                .suffix(&format!(".{ext}"))
                .tempfile()?;
            input.write_all(bytes)?;
            let path = input.into_temp_path();
            let (data, out) = if kind == Video {
                transcode_video(&exe, &path, cfg, progress)?
            } else {
                transcode_audio(&exe, &path, cfg, progress)?
            };
            Ok((data.into(), out))
        }
    }
}
