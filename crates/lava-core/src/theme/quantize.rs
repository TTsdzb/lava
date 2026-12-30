use super::{MonetSeedPreset, RgbColor};
use image::{DynamicImage, ImageFormat, imageops::FilterType};
use material_colors::{
    color::Rgb,
    quantize::{Quantizer, QuantizerCelebi},
    score::Score,
};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum ThemeQuantizeError {
    #[error("读取图片失败 · {0}")]
    Io(#[from] std::io::Error),
    #[error("无法解码图片 · {0}")]
    Image(#[from] image::ImageError),
    #[error("无法解码 AVIF · {0}")]
    Avif(#[from] crate::media::MediaError),
}
pub fn extract_monet_seeds_from_file(path: &Path) -> Result<Vec<RgbColor>, ThemeQuantizeError> {
    extract_monet_seeds_from_bytes(&std::fs::read(path)?)
}
pub fn extract_monet_seeds_from_bytes(bytes: &[u8]) -> Result<Vec<RgbColor>, ThemeQuantizeError> {
    let image = if matches!(image::guess_format(bytes), Ok(ImageFormat::Avif)) {
        DynamicImage::ImageRgba8(crate::media::avif_fallback::decode(bytes)?)
    } else {
        image::load_from_memory(bytes)?
    };
    let image = if image.width().max(image.height()) > 128 {
        image.resize(128, 128, FilterType::Triangle)
    } else {
        image
    };
    // material-colors 0.5 accepts opaque Rgb samples after alpha filtering.
    let pixels: Vec<_> = image
        .to_rgba8()
        .pixels()
        .filter(|p| p[3] >= 128)
        .map(|p| Rgb::new(p[0], p[1], p[2]))
        .collect();
    let fallback = MonetSeedPreset::LavaTerracotta.color();
    if pixels.is_empty() {
        return Ok(vec![fallback]);
    }
    let result = QuantizerCelebi::quantize(&pixels, 128);
    Ok(Score::score(
        &result.color_to_count,
        Some(4),
        Some(fallback.into()),
        Some(true),
    )
    .into_iter()
    .map(Into::into)
    .collect())
}
