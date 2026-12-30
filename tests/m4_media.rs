use lava_core::config::VaultConfig;
use nsh_app_lava::{App, platform::file_url};
use nsh_core::{
    Checked,
    platform::{Idiom, Os},
};
use nsh_engine::{EngineConfig, Environment, Points, Root, Size};
use nsh_testing::Headless;
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, SystemTime},
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const BADGE: &str = "id:assets-tmp-badge";
const EDITOR: &str = "id:editor";
fn png() -> Test<Vec<u8>> {
    Ok(nsh_core::image::decode_data_uri("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")?.1)
}
fn launch(root: &Path, note: &str, auto: bool) -> Test<Headless> {
    fs::write(root.join("draft.md"), note)?;
    let mut cfg = VaultConfig::default();
    cfg.media.auto_transcode_tmp_on_desktop = auto;
    cfg.editor.auto_save_delay_ms = 30000;
    cfg.save_to_vault(root, None)?;
    let mut app = Headless::start(EngineConfig {
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            reduce_motion: true,
            ..Default::default()
        },
        viewport: Size::new(Points(1440.), Points(900.)),
        data_dir: Some(root.join("local")),
        ..EngineConfig::new(Root::of::<App>())
    })
    .map_err(|e| e.to_string())?;
    app.on_open_dialog(vec![root.to_owned()])?;
    app.press("role:button[打开知识库]")?;
    app.press("id:file-/draft.md")?;
    app.wait_for("id:reading-pane")?;
    Ok(app)
}
fn backdate(path: &Path) -> Test {
    fs::File::open(path)?.set_modified(SystemTime::now() - Duration::from_secs(90000))?;
    Ok(())
}
fn pending(root: &Path, name: &str, data: &[u8]) -> Test {
    fs::create_dir(root.join("assets-tmp"))?;
    let path = root.join("assets-tmp").join(name);
    fs::write(&path, data)?;
    backdate(&path)
}
fn command(app: &mut Headless, q: &str) -> Test {
    app.press_key("f1")?;
    app.wait_for("id:palette-command")?;
    app.type_text("label:搜索笔记或命令", q)?;
    app.press_key("enter")?;
    Ok(())
}
fn value(app: &Headless) -> Test<&str> {
    app.screen()
        .input_text(EDITOR)?
        .ok_or_else(|| "missing editor".into())
}

#[test]
fn graduates_on_open() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    pending(root, "x.png", &png()?)?;
    let mut app = launch(root, "![架构|400|center](/assets-tmp/x.png)", true)?;
    app.wait_for_gone(BADGE, Duration::from_secs(8))?;
    app.press("label:编辑")?;
    app.wait_for(EDITOR)?;
    let saved = fs::read_to_string(root.join("draft.md"))?;
    assert!(saved.starts_with("![架构|400|center](/assets/") && saved.ends_with(".avif)"));
    assert_eq!(value(&app)?, saved);
    assert!(!root.join("assets-tmp/x.png").exists());
    Ok(())
}
#[test]
fn dirty_only_link_is_rewritten_in_place() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    pending(root, "x.png", &png()?)?;
    let mut app = launch(root, "草稿😀", false)?;
    app.press("label:编辑")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, " ![图](/assets-tmp/x.png)")?;
    command(&mut app, "media.scan_assets_tmp")?;
    app.wait_for_gone(BADGE, Duration::from_secs(8))?;
    assert!(
        value(&app)?.starts_with("草稿😀 ![图](/assets/"),
        "{}",
        value(&app)?
    );
    assert_eq!(fs::read_to_string(root.join("draft.md"))?, "草稿😀");
    app.press_key("mod+s")?;
    assert_eq!(fs::read_to_string(root.join("draft.md"))?, value(&app)?);
    Ok(())
}
#[test]
fn corrupt_item_is_retryable() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    pending(root, "broken.png", b"bad")?;
    let mut app = launch(root, "test", true)?;
    app.press(BADGE)?;
    app.wait_for("id:assets-tmp-queue")?;
    app.wait_for("broken.png")?;
    let panel = app
        .screen()
        .layout("id:assets-tmp-queue")?
        .ok_or("queue panel")?;
    let badge = app.screen().layout(BADGE)?.ok_or("queue badge")?;
    assert!(!panel.clipped && !badge.clipped);
    assert!(panel.bounds.origin.y.0 + panel.bounds.size.height.0 + 8. <= badge.bounds.origin.y.0);
    app.wait_for("label:重试")?;
    assert_eq!(fs::read(root.join("assets-tmp/broken.png"))?, b"bad");
    fs::write(root.join("assets-tmp/broken.png"), png()?)?;
    backdate(&root.join("assets-tmp/broken.png"))?;
    app.press("label:重试")?;
    app.wait_for_gone(BADGE, Duration::from_secs(8))?;
    Ok(())
}
#[test]
fn video_waits_for_tool() -> Test {
    if std::env::var_os("LAVA_QUEUE_TEST").is_none() {
        let child = Command::new(std::env::current_exe()?)
            .args(["--exact", "video_waits_for_tool"])
            .env("PATH", "")
            .env("LAVA_QUEUE_TEST", "1")
            .status()?;
        assert!(child.success());
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    pending(root, "video.mov", b"movie")?;
    let mut app = launch(root, "test", true)?;
    app.wait_for("id:ffmpeg-banner")?;
    app.wait_for("label:选择路径…")?;
    app.press(BADGE)?;
    app.wait_for("等待 ffmpeg")?;
    let pending = root.join("assets-tmp/video.mov");
    assert!(pending.exists());
    let exe = Path::new("/usr/bin/ffmpeg");
    if exe.is_file() {
        assert!(
            Command::new(exe)
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=size=32x32:duration=0.25",
                    "-c:v",
                    "mpeg4"
                ])
                .arg(&pending)
                .status()?
                .success()
        );
        backdate(&pending)?;
        app.on_open_dialog(vec![exe.to_owned()])?;
        app.press("label:选择路径…")?;
        app.wait_for_gone("id:ffmpeg-banner", Duration::from_secs(5))?;
        app.wait_for_gone(BADGE, Duration::from_secs(8))?;
        assert!(!pending.exists());
        assert_eq!(
            lava_core::config::DeviceConfig::load(&root.join("local/device.json"))?
                .ffmpeg_path
                .as_deref(),
            Some(exe)
        );
    }
    Ok(())
}
#[test]
fn cleanup_respects_recent_protection() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let assets = root.join("assets");
    fs::create_dir(&assets)?;
    for name in ["recent.png", "old.png", "keep.png"] {
        fs::write(assets.join(name), png()?)?;
    }
    backdate(&assets.join("old.png"))?;
    let mut app = launch(root, "![](/assets/keep.png)", true)?;
    command(&mut app, "扫描孤立附件")?;
    app.wait_for("id:orphan-dialog")?;
    app.wait_for("近期同步保护")?;
    let checked = |name: &str| {
        app.screen()
            .accessibility_state(&format!("id:orphan-/assets/{name}.png"))
            .map(|s| s.checked)
    };
    assert_eq!(checked("recent")?, Some(Checked::False));
    assert_eq!(checked("old")?, Some(Checked::True));
    app.press("label:移入回收站")?;
    app.wait_for_gone("id:orphan-dialog", Duration::from_secs(5))?;
    // Headless acknowledges trash requests without mutating the filesystem.
    let trashed: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|req| match req {
            nsh_core::file_dialog::FileRequest::MoveToTrash(path) => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(trashed, [assets.join("old.png")]);
    app.set_environment("Android", |e| {
        e.os = Os::Android;
        e.idiom = Idiom::Phone;
    })?;
    command(&mut app, "扫描孤立附件")?;
    app.wait_for("近期同步保护")?;
    app.press("label:删除所选")?;
    assert!(assets.join("old.png").is_file());
    app.press("id:orphan-/assets/recent.png")?;
    app.wait_for("label:删除所选")?;
    app.press("id:orphan-/assets/recent.png")?;
    app.press("label:删除所选")?;
    app.press("label:确认删除")?;
    app.wait_for_gone("id:orphan-dialog", Duration::from_secs(5))?;
    assert!(!assets.join("old.png").exists());
    assert!(assets.join("recent.png").is_file() && assets.join("keep.png").is_file());
    Ok(())
}
#[test]
fn drop_updates_preview_and_undo() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let path = root.join("图 A.png");
    fs::write(&path, png()?)?;
    let mut app = launch(root, "", true)?;
    app.press("label:分屏")?;
    app.wait_for(EDITOR)?;
    app.type_text(EDITOR, "")?;
    app.drop_files(EDITOR, vec![file_url(&path)])?;
    app.wait_for("label:查看图片 · 图 A")?;
    assert!(value(&app)?.starts_with("![图 A](/assets/") && value(&app)?.ends_with(".avif)"));
    app.press_key("ctrl+z")?;
    assert_eq!(value(&app)?, "");
    Ok(())
}

#[test]
fn paste_files_and_desktop_picker() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut app = launch(root, "😀", true)?;
    app.press("label:编辑")?;
    app.wait_for(EDITOR)?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    let mut event = nsh_core::PasteEvent::default();
    event
        .files
        .push(nsh_core::PastedFile::new("paste.png", "image/png", png()?));
    app.paste(EDITOR, &event)?;
    app.wait_for("未保存")?;
    assert!(value(&app)?.starts_with("😀![paste](/assets/"));
    let file = root.join("drawing.svg");
    fs::write(&file, "<svg/>")?;
    app.on_open_dialog(vec![file])?;
    command(&mut app, "插入媒体文件")?;
    app.wait_until("SVG inserted", Duration::from_secs(3), |screen| {
        screen
            .input_text(EDITOR)
            .is_ok_and(|s| s.is_some_and(|v| v.contains("![drawing](/assets/")))
    })?;
    Ok(())
}

#[test]
fn android_toolbar_keeps_original_bytes() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut app = launch(root, "", true)?;
    app.set_environment("Android", |e| {
        e.os = Os::Android;
        e.idiom = Idiom::Phone;
    })?;
    app.set_viewport(Size::new(Points(393.), Points(852.)))?;
    app.press("label:编辑")?;
    app.wait_for("id:markdown-toolbar")?;
    app.answer_picks_myself();
    app.press("label:媒体链接")?;
    for label in ["从相册选择", "从文件选择"] {
        let layout = app
            .screen()
            .layout(&format!("label:{label}"))?
            .ok_or("mobile picker button")?;
        assert!(layout.bounds.size.height.0 >= 48. && !layout.clipped);
    }
    app.press("label:从相册选择")?;
    let data = png()?;
    app.answer_pick(vec![nsh_core::picker::PickedFile::new(
        "mobile.png",
        "image/png",
        data.clone().into(),
    )])?;
    app.wait_until("mobile insert", Duration::from_secs(3), |screen| {
        screen
            .input_text(EDITOR)
            .is_ok_and(|s| s.is_some_and(|v| v.contains("/assets-tmp/")))
    })?;
    let path = fs::read_dir(root.join("assets-tmp"))?
        .next()
        .ok_or("missing mobile file")??
        .path();
    assert_eq!(fs::read(path)?, data);
    app.press("label:媒体链接")?;
    app.press("label:从文件选择")?;
    app.answer_pick(vec![nsh_core::picker::PickedFile::new(
        "vector.svg",
        "image/svg+xml",
        b"<svg/>".to_vec().into(),
    )])?;
    app.wait_until("mobile svg", Duration::from_secs(3), |screen| {
        screen
            .input_text(EDITOR)
            .is_ok_and(|s| s.is_some_and(|v| v.contains("![vector](/assets/")))
    })?;
    Ok(())
}
