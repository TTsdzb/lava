use lava_core::config::{
    AppearanceMode, DeviceConfig, StaticImageFormat, TextWrapMode, VaultConfig,
};
use nsh_app_lava::App;
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::{fs, time::Duration};
use tempfile::TempDir;
type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const COPY: &str = "target.sync-conflict-20261229-213510-7K9P2QX.md";
fn launch(width: f32, conflict: bool) -> Test<(Headless, TempDir)> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("notes"))?;
    fs::write(root.join("target.md"), "local\ncontext\nkeep\n")?;
    fs::write(
        root.join("notes/a.md"),
        "# 🐈 Rust 中文\n\n参见 [目标](../target.md) 示例。\n\nrust 示例",
    )?;
    fs::write(root.join("b.md"), "Rust")?;
    if conflict {
        fs::write(root.join(COPY), "remote\ncontext\nother\n")?;
    }
    let mut cfg = VaultConfig::default();
    cfg.editor.auto_save_delay_ms = 60_000;
    cfg.save_to_vault(root, None)?;
    let mut app = Headless::start(EngineConfig {
        environment: nsh_engine::Environment {
            reduce_motion: true,
            idiom: if width < 600. {
                Idiom::Phone
            } else {
                Idiom::Desktop
            },
            os: if width < 1200. {
                Os::Android
            } else {
                Os::Linux
            },
            ..Default::default()
        },
        viewport: Size::new(Points(width), Points(852.)),
        data_dir: Some(root.join("local")),
        ..EngineConfig::new(Root::of::<App>())
    })
    .map_err(|e| e.to_string())?;
    app.on_open_dialog(vec![root.to_owned()])?;
    app.press("role:button[打开知识库]")?;
    if width < 600. {
        app.press("label:打开目录")?
    }
    app.press("id:file-/target.md")?;
    app.wait_for("id:reading-pane")?;
    Ok((app, dir))
}
#[test]
fn search_and_reading_find() -> Test {
    let (mut app, _dir) = launch(1440., false)?;
    app.press_key("mod+shift+f")?;
    let input = "id:global-search-input";
    app.type_text(input, "Rust")?;
    app.wait_for("2 篇笔记 · 3 处匹配")?;
    app.press("id:search-case-toggle")?;
    app.wait_for("2 篇笔记 · 2 处匹配")?;
    app.type_text("id:search-dir-filter", "/notes/")?;
    app.wait_for("1 篇笔记 · 1 处匹配")?;
    app.press("id:search-regex-toggle")?;
    app.type_text(input, "[")?;
    app.wait_until("invalid regex", Duration::from_secs(3), |s| {
        s.texts().iter().any(|t| t.contains("正则表达式无效"))
    })?;
    app.clear(input)?;
    app.type_text(input, "R.st")?;
    app.wait_for("id:search-hit-/notes/a.md-0")?;
    app.press("id:search-hit-/notes/a.md-0")?;
    app.wait_for("label:标签页 · a.md")?;
    app.wait_for("1 / 1")?;
    app.press("label:关闭页内查找")?;
    app.press_key("mod+f")?;
    app.type_text("id:reading-find-input", "示例")?;
    app.wait_for("1 / 2")?;
    app.press("label:下一处")?;
    app.wait_for("2 / 2")?;
    app.press("label:上一处")?;
    app.wait_for("1 / 2")?;
    Ok(())
}
#[test]
fn backlinks_and_live_save() -> Test {
    let (mut app, _dir) = launch(1440., false)?;
    app.press_key("mod+shift+b")?;
    app.wait_for("反向链接 (1)")?;
    app.wait_for("id:backlink-0")?;
    let rendered = app.screen().texts().join("");
    assert!(rendered.contains("参见 目标 示例。"), "{rendered}");
    assert!(!rendered.contains("[目标]"));
    app.press("id:backlink-0")?;
    app.wait_for("label:标签页 · a.md")?;
    app.wait_for("1 / 1")?;
    app.press_key("mod+e")?;
    app.type_text("id:editor", "newword ")?;
    app.press_key("mod+s")?;
    app.press_key("mod+shift+f")?;
    app.type_text("id:global-search-input", "newword")?;
    app.wait_for("1 篇笔记 · 1 处匹配")?;
    Ok(())
}
#[test]
fn merge_and_keep_both() -> Test {
    let (mut app, dir) = launch(1440., true)?;
    app.press("id:conflict-badge")?;
    app.wait_for("id:conflict-diff")?;
    app.press("label:保留两份文件")?;
    let root = dir.path();
    assert_eq!(
        fs::read_to_string(root.join(COPY))?,
        "remote\ncontext\nother\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("target.md"))?,
        "local\ncontext\nkeep\n"
    );
    app.press("label:查看文件冲突")?;
    app.wait_for("id:hunk-0-AcceptRemote")?;
    assert_eq!(app.screen().match_texts("id:merged-line-1")?, ["local"]);
    app.press("id:hunk-0-AcceptRemote")?;
    assert_eq!(app.screen().match_texts("id:merged-line-1")?, ["remote"]);
    app.press("id:hunk-1-KeepLocal")?;
    assert_eq!(app.screen().match_texts("id:merged-line-3")?, ["keep"]);
    app.wait_for("text:remote")?;
    app.press("label:保存合并结果")?;
    app.wait_for_gone("id:conflict-dialog", Duration::from_secs(3))?;
    assert_eq!(
        fs::read_to_string(root.join("target.md"))?,
        "remote\ncontext\nkeep\n"
    );
    assert!(app.screen().file_requests().iter().any(
        |r| matches!(r,nsh_core::file_dialog::FileRequest::MoveToTrash(p) if *p==root.join(COPY))
    ));
    Ok(())
}
#[test]
fn mobile_merge_deletes_conflict() -> Test {
    let (mut app, dir) = launch(393., true)?;
    app.press("id:conflict-badge")?;
    app.wait_for("id:hunk-1-AcceptRemote")?;
    app.press("id:hunk-1-AcceptRemote")?;
    app.press("label:保存合并结果")?;
    app.wait_for_gone("id:conflict-badge", Duration::from_secs(5))?;
    assert!(!dir.path().join(COPY).exists());
    assert_eq!(
        fs::read_to_string(dir.path().join("target.md"))?,
        "local\ncontext\nother\n"
    );
    Ok(())
}
#[test]
fn dirty_external_and_clean_reload() -> Test {
    let (mut app, dir) = launch(1440., false)?;
    let path = dir.path().join("target.md");
    app.press_key("mod+shift+b")?;
    app.wait_for("反向链接 (1)")?;
    fs::write(&path, "external")?;
    std::thread::sleep(Duration::from_millis(600));
    app.wait_for("text:external")?;
    app.press_key("mod+e")?;
    app.type_text("id:editor", "draft")?;
    let local = app
        .screen()
        .input_text("id:editor")?
        .ok_or("no buffer")?
        .to_owned();
    fs::write(&path, "disk edit")?;
    std::thread::sleep(Duration::from_millis(600));
    app.wait_for("id:conflict-diff")?;
    assert_eq!(fs::read_to_string(&path)?, "disk edit");
    app.press("label:保留两份文件")?;
    assert_eq!(
        fs::read_to_string(dir.path().join("target-local-copy.md"))?,
        local
    );
    assert_eq!(fs::read_to_string(&path)?, "disk edit");
    assert_eq!(app.screen().input_text("id:editor")?, Some("disk edit"));
    Ok(())
}
#[test]
fn desktop_settings() -> Test {
    let (mut app, dir) = launch(1440., false)?;
    let cfg = || VaultConfig::load_from_vault(dir.path());
    app.press_key("mod+,")?;
    app.wait_for("id:monet-hex-input")?;
    assert_eq!(cfg()?.theme.appearance, AppearanceMode::System);
    app.press("role:radio[群青墨蓝]")?;
    assert_eq!(cfg()?.theme.monet_seed, "#3F5AA9");
    app.clear("id:monet-hex-input")?;
    app.type_text("id:monet-hex-input", "#123ABC")?;
    assert_eq!(cfg()?.theme.monet_seed, "#123ABC");
    app.press("label:浅色代码高亮主题")?;
    app.press("id:syntax-light-github-light")?;
    app.press("label:深色代码高亮主题")?;
    app.press("id:syntax-dark-nord")?;
    assert_eq!(cfg()?.theme.syntax_light, "github-light");
    assert_eq!(cfg()?.theme.syntax_dark, "nord");
    app.press("id:settings-Editor")?;
    app.press("label:增大阅读字号")?;
    app.press("label:不折行")?;
    app.press("label:保存时自动格式化")?;
    assert_eq!(cfg()?.typography.reading_font_size, 17);
    assert_eq!(cfg()?.formatting.dprint.text_wrap, TextWrapMode::Never);
    assert!(!cfg()?.formatting.format_on_save);
    app.press("id:settings-Media")?;
    app.press("label:WebP")?;
    assert_eq!(cfg()?.media.static_image_format, StaticImageFormat::Webp);
    app.press("id:settings-Vault")?;
    assert!(!app.screen().matches("label:移除 .git")?);
    app.type_text("id:ignore-input", "drafts/")?;
    app.press("label:添加")?;
    assert!(cfg()?.vault.ignore_patterns.contains(&"drafts/".into()));
    app.press("label:移除 drafts/")?;
    assert!(!cfg()?.vault.ignore_patterns.contains(&"drafts/".into()));
    app.press("id:settings-Device")?;
    app.press("id:shortcut-formatDocument")?;
    app.press_key("ctrl+shift+k")?;
    let device = DeviceConfig::load(&dir.path().join("local/device.json"))?;
    assert_eq!(device.shortcuts["formatDocument"], "ctrl+shift+k");
    app.press("label:关闭设置")?;
    Ok(())
}
#[test]
fn tablet_tabs() -> Test {
    let (mut app, dir) = launch(1194., false)?;
    app.press("label:设置")?;
    app.wait_for("本机设备与权限")?;
    app.press("id:settings-Appearance")?;
    app.press("role:radio[深色]")?;
    assert_eq!(
        VaultConfig::load_from_vault(dir.path())?.theme.appearance,
        AppearanceMode::Dark
    );
    app.press("id:settings-Device")?;
    app.wait_for("跟随系统壁纸动态莫奈取色")?;
    Ok(())
}
#[test]
fn mobile_monet_and_navigation() -> Test {
    let (mut app, dir) = launch(393., false)?;
    for (name, target) in [
        ("全文搜索", "search-panel"),
        ("反向链接", "backlinks-panel"),
        ("设置", "settings-center"),
    ] {
        app.press("label:打开目录")?;
        app.press(&format!("label:{name}"))?;
        app.wait_for(&format!("id:{target}"))?;
        if name != "设置" {
            app.press("label:关闭侧栏")?
        }
    }
    app.wait_for("直接读写共享目录，可与 Syncthing 等外部工具协作")?;
    for label in ["深浅外观模式", "默认莫奈种子色"] {
        let selector = format!("label:{label}");
        assert!(
            app.screen()
                .layout(&selector)?
                .ok_or("missing row")?
                .bounds
                .size
                .height
                .0
                >= 52.
        );
        app.press(&selector)?;
        for (selector, min) in [
            ("role:radio[浅色]", 48.),
            ("role:radio[松林苔青]", 60.),
            ("id:monet-hex-input", 48.),
            ("label:从图片提色…", 48.),
        ] {
            let height = app
                .screen()
                .layout(selector)?
                .ok_or("missing control")?
                .bounds
                .size
                .height;
            assert!(height.0 >= min, "{selector}: {height}");
        }
        app.press("role:radio[松林苔青]")?;
        app.wait_for("已保存")?;
        app.press("label:返回设置")?;
    }
    app.press("label:跟随系统壁纸动态莫奈取色")?;
    app.press("label:默认莫奈种子色")?;
    app.wait_for("当前生效")?;
    // One 24-bit red pixel and its row padding in a minimal BMP.
    let mut bmp = vec![0u8; 58];
    bmp[..2].copy_from_slice(b"BM");
    for (offset, value) in [
        (2, 58),
        (10, 54),
        (14, 40),
        (18, 1),
        (22, 1),
        (26, 1),
        (28, 24),
        (34, 4),
        (56, 255),
    ] {
        bmp[offset] = value;
    }
    app.answer_picks_myself();
    app.press("label:从图片提色…")?;
    app.answer_pick(vec![nsh_core::picker::PickedFile::new(
        "red.bmp",
        "image/bmp",
        bmp.into(),
    )])?;
    app.wait_for("label:#FF0000")?;
    app.press("label:#FF0000")?;
    assert_eq!(
        VaultConfig::load_from_vault(dir.path())?.theme.monet_seed,
        "#FF0000"
    );
    assert!(
        !DeviceConfig::load(&dir.path().join("local/device.json"))?.android_follow_wallpaper_color
    );
    Ok(())
}

#[test]
fn external_config_awaits_real_watcher() -> Test {
    let (mut app, dir) = launch(1440., false)?;
    app.press_key("mod+shift+b")?;
    app.wait_for("反向链接 (1)")?;
    let mut cfg = VaultConfig::load_from_vault(dir.path())?;
    cfg.vault.ignore_patterns.push("notes/".into());
    cfg.theme.appearance = AppearanceMode::Dark;
    cfg.theme.monet_seed = "#5865FF".into();
    cfg.save_to_vault(dir.path(), None)?;
    std::thread::sleep(Duration::from_millis(600));
    app.wait_for("当前笔记暂无反向链接")?;
    app.press_key("mod+,")?;
    app.wait_for("id:monet-hex-input")?;
    assert!(app.screen().selected("role:radio[深色]")?);
    assert_eq!(
        app.screen().input_text("id:monet-hex-input")?,
        Some("#5865FF")
    );
    Ok(())
}
#[test]
fn protects_later_disk_edit_and_unsaved_search() -> Test {
    let (mut app, dir) = launch(1440., false)?;
    app.press_key("mod+e")?;
    app.type_text("id:editor", "中unsaved")?;
    let original = app
        .screen()
        .input_text("id:editor")?
        .ok_or("draft")?
        .to_owned();
    app.press_key("mod+shift+f")?;
    app.type_text("id:global-search-input", "unsaved")?;
    app.wait(Duration::from_millis(200))?;
    app.wait_for("1 篇笔记 · 1 处匹配")?;
    let disk = dir.path().join("target.md");
    assert!(!fs::read_to_string(&disk)?.contains("unsaved"));
    fs::write(&disk, "first edit")?;
    app.press_key("mod+s")?;
    app.wait_for("id:conflict-diff")?;
    fs::write(&disk, "later edit")?;
    app.press("label:保存合并结果")?;
    app.wait_for("文件已再次更改，请取消并重新打开对比。")?;
    assert_eq!(fs::read_to_string(&disk)?, "later edit");
    app.press("label:取消")?;
    assert_eq!(
        app.screen().input_text("id:editor")?,
        Some(original.as_str())
    );
    app.press_key("mod+s")?;
    app.wait_for("id:hunk-0-AcceptRemote")?;
    app.press("id:hunk-0-AcceptRemote")?;
    app.press("label:保存合并结果")?;
    app.wait_for_gone("id:conflict-dialog", Duration::from_secs(3))?;
    assert_eq!(app.screen().input_text("id:editor")?, Some("later edit"));
    Ok(())
}
