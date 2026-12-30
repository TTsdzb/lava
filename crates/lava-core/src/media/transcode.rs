use super::{MediaError, avif_fallback};
use crate::config::{MediaConfig, StaticImageFormat};
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage,
    imageops::{self, FilterType::Lanczos3},
};
use std::{borrow::Cow, io::Cursor};
use webp_animation::prelude::{Encoder, EncoderOptions, EncodingConfig};

fn dimensions((w, h): (u32, u32), max: u32) -> (u32, u32) {
    let long = w.max(h);
    if max == 0 || long <= max {
        return (w, h);
    }
    let scale =
        |n| ((u64::from(n) * u64::from(max) + u64::from(long) / 2) / u64::from(long)).max(1) as u32;
    (scale(w), scale(h))
}
fn webp(size: (u32, u32), cfg: &MediaConfig) -> Result<Encoder, MediaError> {
    Encoder::new_with_options(
        size,
        EncoderOptions {
            encoding_config: Some(EncodingConfig::new_lossy(cfg.image_quality.min(100) as f32)),
            ..Default::default()
        },
    )
    .map_err(MediaError::codec)
}

pub(super) fn still<'a>(
    bytes: &'a [u8],
    ext: &str,
    cfg: &MediaConfig,
) -> Result<(Cow<'a, [u8]>, &'static str), MediaError> {
    let rgba = if ext == "avif" {
        let decoded = avif_fallback::decode(bytes)?;
        if cfg.max_long_edge == 0 || decoded.width().max(decoded.height()) <= cfg.max_long_edge {
            return Ok((bytes.into(), "avif"));
        }
        decoded
    } else {
        let mut decoder = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()?
            .into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut img = DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        img.into_rgba8()
    };
    let (w, h) = dimensions(rgba.dimensions(), cfg.max_long_edge);
    let pixels = if rgba.dimensions() == (w, h) {
        rgba
    } else {
        imageops::resize(&rgba, w, h, Lanczos3)
    };
    match cfg.static_image_format {
        StaticImageFormat::Avif => {
            let q = cfg.image_quality.clamp(1, 100) as f32;
            let data: Vec<_> = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3]))
                .collect();
            let encoded = ravif::Encoder::new()
                .with_quality(q)
                .with_speed(6)
                .with_alpha_quality(q)
                .encode_rgba(ravif::Img::new(&data, w as usize, h as usize))
                .map_err(MediaError::codec)?;
            Ok((encoded.avif_file.into(), "avif"))
        }
        StaticImageFormat::Webp => {
            let mut encoder = webp((w, h), cfg)?;
            encoder.add_frame(&pixels, 0).map_err(MediaError::codec)?;
            Ok((
                encoder
                    .finalize(20)
                    .map_err(MediaError::codec)?
                    .to_vec()
                    .into(),
                "webp",
            ))
        }
    }
}

pub(super) fn animated(bytes: &[u8], ext: &str, cfg: &MediaConfig) -> Result<Vec<u8>, MediaError> {
    let mut stream = None;
    let mut timestamp = 0i32;
    let mut push = |frame: &RgbaImage, delay: u32| -> Result<(), MediaError> {
        let size = dimensions(frame.dimensions(), cfg.max_long_edge);
        if stream.is_none() {
            stream = Some(webp(size, cfg)?);
        }
        let encoder = stream.as_mut().ok_or(MediaError::Unsupported)?;
        let scaled;
        let output = if size == frame.dimensions() {
            frame
        } else {
            scaled = imageops::resize(frame, size.0, size.1, Lanczos3);
            &scaled
        };
        encoder
            .add_frame(output, timestamp)
            .map_err(MediaError::codec)?;
        timestamp = timestamp
            .checked_add(if delay == 0 { 20 } else { delay as i32 })
            .ok_or_else(|| MediaError::codec("动图时长超出限制"))?;
        Ok(())
    };
    if ext == "gif" {
        // image's gif 0.14 adapter requests RGBA, then composites partial frames
        // with Keep/Background/Previous onto the persistent logical screen.
        let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes))?;
        for frame in decoder.into_frames() {
            let frame = frame?;
            let (ms, den) = frame.delay().numer_denom_ms();
            push(frame.buffer(), ms / den)?;
        }
    } else {
        apng(bytes, &mut push)?;
    }
    stream
        .ok_or(MediaError::Unsupported)?
        .finalize(timestamp)
        .map(|data| data.to_vec())
        .map_err(MediaError::codec)
}

fn apng(
    bytes: &[u8],
    push: &mut dyn FnMut(&RgbaImage, u32) -> Result<(), MediaError>,
) -> Result<(), MediaError> {
    use png::{BlendOp, ColorType, DisposeOp};
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(MediaError::codec)?;
    let info = reader.info();
    let count = info
        .animation_control()
        .ok_or(MediaError::Unsupported)?
        .num_frames;
    let size = reader.output_buffer_size().ok_or(MediaError::Unsupported)?;
    if u64::from(info.width) * u64::from(info.height) > 64 * 1024 * 1024 {
        return Err(MediaError::codec("动图画布过大"));
    }
    let mut canvas = RgbaImage::new(info.width, info.height);
    let mut buf = vec![0; size];
    // An IDAT before the first fcTL is a poster, not part of the animation.
    if info.frame_control().is_none() {
        reader.next_frame(&mut buf).map_err(MediaError::codec)?;
    }
    for _ in 0..count {
        let out = reader.next_frame(&mut buf).map_err(MediaError::codec)?;
        let frame = reader
            .info()
            .frame_control()
            .ok_or(MediaError::Unsupported)?;
        let (x, y) = (i64::from(frame.x_offset), i64::from(frame.y_offset));
        let mut patch = RgbaImage::new(out.width, out.height);
        for (dst, p) in patch
            .pixels_mut()
            .zip(buf[..out.buffer_size()].chunks_exact(out.color_type.samples()))
        {
            *dst = match out.color_type {
                ColorType::Rgba => Rgba([p[0], p[1], p[2], p[3]]),
                ColorType::Rgb => Rgba([p[0], p[1], p[2], 255]),
                ColorType::Grayscale => Rgba([p[0], p[0], p[0], 255]),
                ColorType::GrayscaleAlpha => Rgba([p[0], p[0], p[0], p[1]]),
                ColorType::Indexed => return Err(MediaError::Unsupported),
            };
        }
        let previous = (frame.dispose_op == DisposeOp::Previous).then(|| {
            imageops::crop_imm(
                &canvas,
                frame.x_offset,
                frame.y_offset,
                out.width,
                out.height,
            )
            .to_image()
        });
        match frame.blend_op {
            BlendOp::Source => imageops::replace(&mut canvas, &patch, x, y),
            BlendOp::Over => imageops::overlay(&mut canvas, &patch, x, y),
        }
        let den = if frame.delay_den == 0 {
            100
        } else {
            u32::from(frame.delay_den)
        };
        let ms = (1000 * u32::from(frame.delay_num) + den / 2) / den;
        push(&canvas, ms.max(1))?;
        match frame.dispose_op {
            DisposeOp::None => {}
            DisposeOp::Background => {
                patch.fill(0);
                imageops::replace(&mut canvas, &patch, x, y)
            }
            DisposeOp::Previous => {
                if let Some(saved) = previous {
                    imageops::replace(&mut canvas, &saved, x, y)
                }
            }
        }
    }
    Ok(())
}
