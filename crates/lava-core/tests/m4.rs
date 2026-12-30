#![cfg(not(target_os = "android"))]

use image::{AnimationDecoder, DynamicImage, ImageFormat, Rgba, RgbaImage};
use lava_core::{
    config::{AudioFormat, MediaConfig, StaticImageFormat},
    links::VaultPath,
    media::{IngestTarget::*, *},
    vault::IgnoreRules,
};
use std::{
    fs,
    io::Cursor,
    path::Path,
    process::Command,
    time::{Duration, SystemTime},
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
fn picture(format: ImageFormat) -> Test<Vec<u8>> {
    let mut cursor = Cursor::new(vec![]);
    DynamicImage::new_rgb8(32, 16).write_to(&mut cursor, format)?;
    Ok(cursor.into_inner())
}
fn store(root: &Path, data: &[u8], name: &str, target: IngestTarget) -> Test<IngestResult> {
    Ok(ingest_media_bytes(
        root,
        data,
        name,
        target,
        &MediaConfig::default(),
        None,
        None,
    )?)
}
fn graduate(root: &Path, name: &str) -> GraduationResult {
    graduate_tmp_asset(
        root,
        name,
        &MediaConfig::default(),
        &IgnoreRules::default(),
        None,
        None,
        &mut |_| {},
    )
}
#[test]
fn dedup_collision_and_passthrough() -> Test {
    let dir = tempfile::tempdir()?;
    let data = b"<svg/>";
    let hash = blake3::hash(data).to_hex();
    let first = store(dir.path(), data, "file.SVG", DesktopCompress)?;
    assert_eq!(
        first.markdown_embed,
        format!("![file](/assets/{}.svg)", &hash[..16])
    );
    let time = first.asset.disk_path.metadata()?.modified()?;
    let second = store(dir.path(), data, "file.svg", MobileTmp)?;
    assert!(second.asset.deduplicated);
    assert_eq!(time, second.asset.disk_path.metadata()?.modified()?);
    let mut path = first.asset.disk_path;
    for length in [24, 64] {
        fs::write(&path, b"collision")?;
        let new = store(dir.path(), data, "x.svg", DesktopCompress)?.asset;
        assert_eq!(fs::read(path)?, b"collision");
        assert_eq!(
            new.vault_path.as_str(),
            format!("/assets/{}.svg", &hash[..length])
        );
        path = new.disk_path;
    }
    assert!(persist_content_addressed(dir.path(), "../", data, "svg", None).is_err());
    Ok(())
}

#[test]
fn stills_orientation_resize_cache_and_avif_passthrough() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut jpg = picture(ImageFormat::Jpeg)?;
    // EXIF little-endian IFD with Orientation=6 (90 degrees clockwise).
    jpg.splice(2..2,*b"\xff\xe1\x00\x22Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0");
    for (name, data, expected) in [
        ("x.png", picture(ImageFormat::Png)?, (16, 8)),
        ("x.jpg", jpg, (8, 16)),
    ] {
        for format in [StaticImageFormat::Avif, StaticImageFormat::Webp] {
            let cfg = MediaConfig {
                static_image_format: format,
                max_long_edge: 16,
                ..Default::default()
            };
            let file = ingest_media_bytes(root, &data, name, DesktopCompress, &cfg, None, None)?
                .asset
                .disk_path;
            if format == StaticImageFormat::Webp {
                assert_eq!(image::image_dimensions(file)?, expected);
                continue;
            }
            let png = decode_avif_to_cached_png(&file, root)?;
            assert_eq!(image::image_dimensions(&png)?, expected);
            let prior = SystemTime::now() - Duration::from_secs(300);
            fs::File::open(&png)?.set_modified(prior)?;
            let modified = png.metadata()?.modified()?;
            assert_eq!(decode_avif_to_cached_png(&file, root)?, png);
            assert_eq!(png.metadata()?.modified()?, modified);
            assert!(
                ingest_media_file(root, &file, DesktopCompress, &cfg, None, None)?
                    .asset
                    .deduplicated
            );
            let smaller = MediaConfig {
                max_long_edge: 8,
                ..cfg
            };
            let other =
                ingest_media_file(root, &file, DesktopCompress, &smaller, None, None)?.asset;
            assert_ne!(other.disk_path, file);
            assert_eq!(
                image::image_dimensions(decode_avif_to_cached_png(&other.disk_path, root)?)?,
                (expected.0 / 2, expected.1 / 2)
            );
        }
    }
    Ok(())
}

#[test]
fn animated_conversions() -> Test {
    let dir = tempfile::tempdir()?;
    let red = RgbaImage::from_pixel(32, 16, Rgba([255, 0, 0, 255]));
    let blue = RgbaImage::from_pixel(32, 16, Rgba([0, 0, 255, 255]));
    let mut gif = Vec::new();
    let mut apng = Vec::new();
    {
        let mut enc = gif::Encoder::new(&mut gif, 32, 16, &[])?;
        for frame in [&red, &blue] {
            enc.write_frame(&gif::Frame::from_rgba(32, 16, &mut frame.to_vec()))?;
        }
        let mut enc = png::Encoder::new(&mut apng, 32, 16);
        enc.set_color(png::ColorType::Rgba);
        enc.set_animated(2, 0)?;
        let mut writer = enc.write_header()?;
        writer.write_image_data(&red)?;
        writer.set_frame_dimension(16, 16)?;
        writer.set_frame_position(16, 0)?;
        writer.set_frame_delay(1, 10)?;
        writer.write_image_data(&blue.as_raw()[..16 * 16 * 4])?;
    }
    for (name, data) in [("x.gif", gif), ("x.png", apng)] {
        assert_eq!(
            classify_media(&name[2..], &data),
            Some(MediaKind::AnimatedImage)
        );
        let cfg = MediaConfig {
            max_long_edge: 16,
            ..Default::default()
        };
        let result =
            ingest_media_bytes(dir.path(), &data, name, DesktopCompress, &cfg, None, None)?;
        let webp = fs::read(&result.asset.disk_path)?;
        assert_eq!(
            classify_media("webp", &webp),
            Some(MediaKind::AnimatedImage)
        );
        let frames = image::codecs::webp::WebPDecoder::new(Cursor::new(&webp))?
            .into_frames()
            .collect_frames()?;
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].buffer().dimensions(), (16, 8));
        assert!(frames[1].buffer().get_pixel(14, 5)[2] > 200);
        if name.ends_with("png") {
            assert!(frames[1].buffer().get_pixel(1, 5)[0] > 200)
        }
        assert!(
            store(dir.path(), &webp, "movie.webp", DesktopCompress)?
                .asset
                .deduplicated
        );
    }
    Ok(())
}

#[test]
fn graduation_preserves_literals_and_retries_after_read_error() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let asset = store(root, &picture(ImageFormat::Png)?, "原图.png", MobileTmp)?.asset;
    let old = asset.vault_path.as_str();
    let name = asset.vault_path.file_name().ok_or("name")?;
    assert!(old.starts_with("/assets-tmp/"));
    let now = SystemTime::now();
    for n in [".syncthing.abc.tmp", ".lava-tmp-1", "sync.tmp"] {
        fs::write(root.join("assets-tmp").join(n), "junk")?;
    }
    assert!(list_graduatable_tmp_assets(root, now, MIN_TMP_AGE)?.is_empty());
    assert_eq!(
        list_graduatable_tmp_assets(root, now + Duration::from_secs(4), MIN_TMP_AGE)?.len(),
        1
    );
    let note = root.join("文档.md");
    let src = format!("![架构|400|center]({old})\n\n```\n{old}\n```");
    fs::write(&note, &src)?;
    let bad = root.join("broken.md");
    fs::write(&bad, [255])?;
    let GraduationResult::RewriteFailed { new_asset, .. } = graduate(root, name) else {
        return Err("rewrite should have failed".into());
    };
    assert!(new_asset.disk_path.is_file() && asset.disk_path.is_file());
    assert_eq!(fs::read_to_string(&note)?, src);
    fs::write(&bad, format!("[引用](.{old}#图)"))?;
    let GraduationResult::Graduated {
        new_path,
        updated_notes,
        rewritten_links,
        ..
    } = graduate(root, name)
    else {
        return Err("retry failed".into());
    };
    assert!(new_path.as_str().starts_with("/assets/") && new_path.as_str().ends_with(".avif"));
    assert_eq!(new_path, new_asset.vault_path);
    assert_eq!((updated_notes.len(), rewritten_links), (2, 2));
    assert_eq!(
        fs::read_to_string(&note)?,
        src.replacen(old, new_path.as_str(), 1)
    );
    assert!(!asset.disk_path.exists());
    let broken = store(root, b"bad", "bad.png", MobileTmp)?.asset;
    let before = fs::read(&note)?;
    assert!(matches!(
        graduate(root, broken.vault_path.file_name().ok_or("name")?),
        GraduationResult::Failed { .. }
    ));
    assert_eq!(fs::read(&note)?, before);
    assert!(broken.disk_path.exists());
    Ok(())
}

#[test]
fn missing_ffmpeg() -> Test {
    // Isolate PATH from concurrent tests without mutating the process environment.
    if std::env::var_os("LAVA_NO_FFMPEG_TEST").is_none() {
        let child = Command::new(std::env::current_exe()?)
            .args(["--exact", "missing_ffmpeg"])
            .env("PATH", "")
            .env("LAVA_NO_FFMPEG_TEST", "1")
            .status()?;
        assert!(child.success());
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let data = b"no ffmpeg";
    for name in ["sample.mov", "sample.mp3"] {
        let copy = store(dir.path(), data, name, DesktopCompress)?;
        assert!(copy.missing_ffmpeg && copy.asset.vault_path.as_str().starts_with("/assets/"));
        assert_eq!(fs::read(copy.asset.disk_path)?, data);
        let tmp = store(dir.path(), data, name, MobileTmp)?.asset;
        assert!(matches!(
            graduate(dir.path(), tmp.vault_path.file_name().ok_or("name")?),
            GraduationResult::WaitingFfmpeg
        ));
        assert!(tmp.disk_path.exists());
    }
    Ok(())
}

#[test]
fn real_ffmpeg() -> Test {
    let exe = Path::new("/usr/bin/ffmpeg");
    if !exe.is_file() {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("test sample.mkv");
    assert!(
        Command::new(exe)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=32x32:duration=0.5",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=0.5",
                "-c:v",
                "ffv1",
                "-c:a",
                "pcm_s16le"
            ])
            .arg(&input)
            .status()?
            .success()
    );
    let mut progress = vec![];
    let (mp4, ext) = transcode_video(exe, &input, &MediaConfig::default(), |n| progress.push(n))?;
    assert_eq!(ext, "mp4");
    assert!(mp4.windows(4).any(|b| b == b"avc1"));
    assert!(progress.len() > 2 && progress.iter().all(|p| (0.0..=1.0).contains(p)));
    for (audio_format, expected, marker) in [
        (AudioFormat::M4a, "m4a", b"mp4a"),
        (AudioFormat::Opus, "opus", b"OggS"),
    ] {
        let cfg = MediaConfig {
            audio_format,
            ..Default::default()
        };
        let (data, ext) = transcode_audio(exe, &input, &cfg, |_| {})?;
        assert_eq!(ext, expected);
        assert!(data.windows(4).any(|b| b == marker));
    }
    Ok(())
}
#[test]
fn orphan_references_and_age() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir_all(root.join("assets"))?;
    fs::create_dir_all(root.join("assets-tmp"))?;
    let now = SystemTime::now();
    for name in [
        "assets/disk",
        "assets-tmp/dirty",
        "assets/new",
        "assets-tmp/old",
        "assets/.hidden",
    ] {
        fs::write(root.join(name), b"a")?;
    }
    fs::File::open(root.join("assets-tmp/old"))?.set_modified(now - Duration::from_secs(90000))?;
    fs::write(root.join("n.md"), "[doc](assets/disk)")?;
    fs::write(root.join("draft.md"), "")?;
    let dirty = [(
        VaultPath::from_vault_root("draft.md")?,
        "![](/assets-tmp/dirty)".into(),
    )];
    let result = scan_orphan_assets(root, &IgnoreRules::default(), &dirty, now)?;
    assert_eq!(result.len(), 2);
    assert!(
        result
            .iter()
            .any(|a| a.path.as_str() == "/assets/new" && a.recent_sync_protected)
    );
    assert!(
        result
            .iter()
            .any(|a| a.path.as_str() == "/assets-tmp/old" && !a.recent_sync_protected)
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn rejects_symlinks_and_escapes() -> Test {
    use std::os::unix::fs::symlink;
    let vault = tempfile::tempdir()?;
    let outside = tempfile::tempdir()?;
    let root = vault.path();
    let path = outside.path().join("original.svg");
    fs::write(&path, b"do not replace")?;
    symlink(outside.path(), root.join("assets-tmp"))?;
    assert!(list_graduatable_tmp_assets(root, SystemTime::now(), Duration::ZERO).is_err());
    assert!(matches!(
        graduate(root, "original.svg"),
        GraduationResult::Failed { .. }
    ));
    assert!(matches!(
        graduate(root, "../original.svg"),
        GraduationResult::Failed { .. }
    ));
    let data = b"<svg/>";
    fs::create_dir(root.join("assets"))?;
    let target = root.join(format!("assets/{}.svg", &blake3::hash(data).to_hex()[..16]));
    symlink(&path, target)?;
    assert!(store(root, data, "original.svg", DesktopCompress).is_err());
    assert!(scan_orphan_assets(root, &IgnoreRules::default(), &[], SystemTime::now())?.is_empty());
    assert_eq!(fs::read(path)?, b"do not replace");
    Ok(())
}
