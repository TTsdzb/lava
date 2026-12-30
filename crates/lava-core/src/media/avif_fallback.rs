use super::{
    MediaError,
    naming::{directory, regular_file},
};
use crate::vault::atomic_write;
use image::{Rgba, RgbaImage};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(crate) fn decode(bytes: &[u8]) -> Result<RgbaImage, MediaError> {
    let buf = zenavif::decode(bytes).map_err(MediaError::codec)?;
    let channels = buf.format().channels();
    let stride = buf.format().bytes_per_pixel();
    if !(1..=4).contains(&channels) || !(stride == channels || stride == 2 * channels) {
        return Err(MediaError::Unsupported);
    }
    let mut image = RgbaImage::new(buf.width(), buf.height());
    for (row, out) in buf.rows().zip(image.rows_mut()) {
        for (p, dst) in row.chunks_exact(stride).zip(out) {
            let sample = |i: usize| {
                if stride == channels {
                    p[i]
                } else {
                    let j = i * 2;
                    (u16::from_ne_bytes([p[j], p[j + 1]]) / 257) as u8
                }
            };
            let alpha = if channels.is_multiple_of(2) {
                sample(channels - 1)
            } else {
                255
            };
            *dst = if channels < 3 {
                Rgba([sample(0), sample(0), sample(0), alpha])
            } else {
                Rgba([sample(0), sample(1), sample(2), alpha])
            };
        }
    }
    Ok(image)
}

fn png_bytes(image: &RgbaImage) -> Result<Vec<u8>, MediaError> {
    use image::ImageEncoder;
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes).write_image(
        image,
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(bytes)
}

pub fn decode_avif_to_cached_png(
    avif_path: &Path,
    cache_dir: &Path,
) -> Result<PathBuf, MediaError> {
    let bytes = fs::read(avif_path)?;
    let dir = directory(cache_dir, "avif-decode", true)?;
    let path = dir.join(format!("{}.png", &blake3::hash(&bytes).to_hex()[..16]));
    static DECODE: Mutex<()> = Mutex::new(());
    let _guard = DECODE.lock().unwrap_or_else(|e| e.into_inner());
    if !regular_file(&path)? {
        atomic_write(&path, &png_bytes(&decode(&bytes)?)?, None)?;
    }
    Ok(path)
}
