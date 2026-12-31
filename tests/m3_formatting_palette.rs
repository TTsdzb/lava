use lava_core::config::{AppearanceMode, DeviceConfig, TextWrapMode, VaultConfig};
use nsh_app_lava::App;
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::{fs, time::Duration};
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const EDITOR: &str = "id:editor";
const QUERY: &str = "label:搜索笔记或命令";
const PALETTE: &str = "id:palette-command";
const UNFORMATTED_NOTE: &str = "---\ndate: 2026-01-01\n---\n\n中A";

fn launch(src: &str, mobile: bool, live: bool, delay: u64) -> TestResult<(Headless, TempDir)> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("draft.md"), src)?;
    fs::write(
        root.join("Async Runtime.md"),
        "# Runtime\n\n## Pipeline\n\nTarget",
    )?;
    fs::write(root.join("Another section right here.md"), "decoy")?;
    let mut config = VaultConfig::default();
    config.editor.enhancements.cjk_auto_space_on_edit = live;
    config.editor.auto_save_delay_ms = delay;
    config.save_to_vault(root, None)?;
    let environment = nsh_engine::Environment {
        reduce_motion: true,
        idiom: if mobile { Idiom::Phone } else { Idiom::Desktop },
        os: if mobile { Os::Android } else { Os::Linux },
        ..Default::default()
    };
    let mut app = Headless::start(EngineConfig {
        environment,
        viewport: Size::new(Points(if mobile { 393. } else { 1440. }), Points(850.)),
        data_dir: Some(root.join("local")),
        ..EngineConfig::new(Root::of::<App>())
    })
    .map_err(|e| e.to_string())?;
    app.on_open_dialog(vec![root.to_owned()])?;
    app.press("role:button[打开知识库]")?;
    if mobile {
        app.press("label:打开目录")?
    }
    app.press("id:file-/draft.md")?;
    app.wait_for("id:reading-pane")?;
    Ok((app, dir))
}
fn editing(src: &str) -> TestResult<(Headless, TempDir)> {
    let (mut app, dir) = launch(src, false, false, 10000)?;
    app.press_key("mod+e")?;
    app.type_text(EDITOR, "")?;
    Ok((app, dir))
}
fn value(app: &Headless) -> TestResult<&str> {
    app.screen()
        .input_text(EDITOR)?
        .ok_or_else(|| "missing editor text".into())
}
fn disk(dir: &TempDir) -> std::io::Result<String> {
    fs::read_to_string(dir.path().join("draft.md"))
}
fn command(app: &mut Headless, q: &str) -> TestResult {
    app.press_key("f1")?;
    app.wait_for(PALETTE)?;
    app.type_text(QUERY, q)?;
    app.press_key("enter")?;
    assert!(!app.screen().matches(PALETTE)?, "{q}");
    Ok(())
}

#[test]
fn save_is_one_undo_step() -> TestResult {
    let src = "---\ndate: yesterday\nlast-update: old # keep\n---\n\n#    中文Rust\n\n> [!tip]+ 标题\n> ||内容|| ==重点== $a_b$\n\n- [/] 任务\n\n$$\na_b\n$$";
    let (mut app, dir) = editing(src)?;
    app.press_key("mod+s")?;
    let saved = disk(&dir)?;
    assert_eq!(value(&app)?, saved);
    assert!(saved.contains("# 中文 Rust"));
    assert!(saved.contains("last-update: ") && !saved.contains("old") && saved.contains(" # keep"));
    for part in [
        "> [!tip]+ 标题\n> ||内容|| ==重点== $a_b$",
        "- [/] 任务",
        "$$\na_b\n$$",
    ] {
        assert!(saved.contains(part), "{saved}")
    }
    app.press_key("ctrl+z")?;
    assert_eq!(value(&app)?, src);
    Ok(())
}
#[test]
fn plain_save_and_leave() -> TestResult {
    let (mut app, dir) = editing("中A")?;
    app.press_key("mod+s")?;
    assert_eq!(disk(&dir)?, "中 A");
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "文")?;
    app.press_key("mod+e")?;
    assert_eq!(disk(&dir)?, "中 A 文");
    app.wait_for("text:中 A 文")?;
    Ok(())
}
#[test]
fn composition_defers_save() -> TestResult {
    let (mut app, dir) = editing("中A")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "!")?;
    app.compose(EDITOR, "zhong")?;
    // While composing the platform reserves all keystrokes for the IME.
    app.press("id:save-note")?;
    assert_eq!(disk(&dir)?, "中A");
    app.compose(EDITOR, "")?;
    assert_eq!(disk(&dir)?, "中 A!");
    Ok(())
}
#[test]
fn autosave_raw_then_switch() -> TestResult {
    let (mut app, dir) = launch("---\ndate: test\n---\n中", false, false, 150)?;
    app.press_key("mod+e")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "A")?;
    app.wait(Duration::from_millis(300))?;
    assert_eq!(disk(&dir)?, "---\ndate: test\n---\n中A");
    app.press("id:file-/Async Runtime.md")?;
    assert!(disk(&dir)?.contains("last-update: "));
    assert!(disk(&dir)?.ends_with("中 A"));
    Ok(())
}
#[test]
fn quick_switch_and_commands() -> TestResult {
    let (mut app, dir) = launch("中A", false, false, 10000)?;
    app.press_key("mod+p")?;
    app.type_text(QUERY, "> cjk spacing")?;
    app.press_key("enter")?;
    assert_eq!(disk(&dir)?, "中 A");
    app.wait_for("text:中 A")?;
    app.press_key("mod+p")?;
    app.type_text(QUERY, "asr")?;
    app.press_key("enter")?;
    app.wait_for("label:标签页 · Async Runtime.md")?;
    app.press_key("mod+p")?;
    app.type_text(QUERY, "#ppl")?;
    app.wait_for("text:Async Runtime › Pipeline")?;
    app.press_key("enter")?;
    assert!(!app.screen().matches(PALETTE)?);
    Ok(())
}
#[test]
fn palette_dismissal() -> TestResult {
    let (mut app, _dir) = editing("abc")?;
    app.press_key("mod+shift+p")?;
    app.type_text(QUERY, "格式化")?;
    app.wait_for("text:格式化当前文档")?;
    app.press_key("escape")?;
    assert!(app.screen().matches(PALETTE)?);
    assert_eq!(app.screen().input_text(QUERY)?, Some(""));
    app.press_key("escape")?;
    assert!(!app.screen().matches(PALETTE)?);
    app.press("id:open-palette")?;
    app.press_at(
        "id:palette-backdrop",
        nsh_core::Point::new(Points(16.), Points(20.)),
    )?;
    assert!(!app.screen().matches(PALETTE)?);
    Ok(())
}
#[test]
fn palette_enacts_commands() -> TestResult {
    let (mut app, _dir) = editing("#    中A,中文!")?;
    command(&mut app, "仅规范化")?;
    assert_eq!(value(&app)?, "# 中A,中文!");
    command(&mut app, "中文标点")?;
    assert_eq!(value(&app)?, "# 中A，中文！");
    command(&mut app, "中英间距")?;
    assert_eq!(value(&app)?, "# 中 A，中文！");
    command(&mut app, "last-update")?;
    assert!(value(&app)?.starts_with("---\nlast-update: "));
    Ok(())
}
#[test]
fn format_selection() -> TestResult {
    let (mut app, _dir) = editing("😀中A\n\n中B")?;
    app.press_keys(&["ctrl+home", "shift+end"])?;
    command(&mut app, "格式化当前文档")?;
    assert_eq!(value(&app)?, "😀中 A\n\n中B");
    Ok(())
}
#[test]
fn format_table() -> TestResult {
    let (mut app, _dir) = editing("A\n\n|a|b|\n|-|-|\n|long|b|")?;
    app.press_key("ctrl+end")?;
    command(&mut app, "表格")?;
    assert_eq!(
        value(&app)?,
        "A\n\n| a    | b |\n| ---- | - |\n| long | b |"
    );
    Ok(())
}
#[test]
fn live_typing() -> TestResult {
    let (mut app, _dir) = launch("`中` 中", false, true, 10000)?;
    app.press_key("mod+e")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "a")?;
    app.type_text(EDITOR, "b")?;
    assert_eq!(value(&app)?, "`中` 中 ab");
    app.press_keys(&["ctrl+home", "right", "right"])?;
    app.type_text(EDITOR, "a")?;
    assert_eq!(value(&app)?, "`中a` 中 ab");
    Ok(())
}
#[test]
fn shortcut_recording() -> TestResult {
    let (mut app, dir) = editing("中A")?;
    command(&mut app, "自定义快捷键")?;
    app.press("id:shortcut-formatDocument")?;
    app.press_key("ctrl+shift+k")?;
    let cfg = DeviceConfig::load(&dir.path().join("local/device.json"))?;
    assert_eq!(cfg.shortcuts["formatDocument"], "ctrl+shift+k");
    app.press("label:关闭快捷键设置")?;
    app.press_key("shift+alt+f")?;
    assert_eq!(value(&app)?, "中A");
    app.press_key("ctrl+shift+k")?;
    assert_eq!(value(&app)?, "中 A");
    Ok(())
}
#[test]
fn preferences_persist() -> TestResult {
    let (mut app, dir) = editing("中A")?;
    command(&mut app, "保存时自动格式化")?;
    command(&mut app, "段落换行策略")?;
    command(&mut app, "切换深浅外观")?;
    let cfg = VaultConfig::load_from_vault(dir.path())?;
    assert!(!cfg.formatting.format_on_save);
    assert_eq!(cfg.formatting.dprint.text_wrap, TextWrapMode::Always);
    assert_ne!(cfg.theme.appearance, AppearanceMode::System);
    Ok(())
}
#[test]
fn mobile_palette() -> TestResult {
    let (mut app, dir) = launch("中A", true, false, 10000)?;
    app.press("id:open-palette")?;
    app.type_text(QUERY, "自动加空格")?;
    app.press_key("enter")?;
    assert_eq!(disk(&dir)?, "中 A");
    Ok(())
}

#[test]
fn reading_mode_checks_external_changes_and_refreshes() -> TestResult {
    let (mut app, dir) = launch("中A", false, false, 10000)?;
    command(&mut app, "last-update")?;
    assert!(disk(&dir)?.starts_with("---\nlast-update: "));
    assert!(disk(&dir)?.ends_with("中A"));
    // Issue Format Document immediately, before the watcher reloads the clean
    // tab. Typing a palette query here races the external change notification.
    fs::write(dir.path().join("draft.md"), "external")?;
    app.press_key("shift+alt+f")?;
    app.wait_for("笔记已在外部更改，重新打开后再试。")?;
    assert_eq!(disk(&dir)?, "external");
    // A clean tab follows the watcher after the rejected write.
    app.wait_for("text:external")?;
    app.press_key("mod+e")?;
    assert_eq!(value(&app)?, "external");
    Ok(())
}

#[test]
fn untouched_split_and_close_preserve_note() -> TestResult {
    let (mut app, dir) = editing(UNFORMATTED_NOTE)?;
    app.press_key("mod+\\")?;
    app.wait_for("id:split-pane")?;
    app.press("label:阅读")?;
    app.wait_for("id:reading-pane")?;
    assert_eq!(disk(&dir)?, UNFORMATTED_NOTE);
    app.press_key("mod+e")?;
    app.wait_for(EDITOR)?;
    app.press_key("mod+w")?;
    assert!(!app.screen().matches(EDITOR)?);
    assert_eq!(disk(&dir)?, UNFORMATTED_NOTE);
    Ok(())
}

#[test]
fn undo_before_reading_preserves_note() -> TestResult {
    let (mut app, dir) = editing(UNFORMATTED_NOTE)?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "文")?;
    assert_eq!(value(&app)?, format!("{UNFORMATTED_NOTE}文"));
    app.press_key("ctrl+z")?;
    assert_eq!(value(&app)?, UNFORMATTED_NOTE);
    app.press("label:阅读")?;
    app.wait_for("id:reading-pane")?;
    assert_eq!(disk(&dir)?, UNFORMATTED_NOTE);
    Ok(())
}

#[test]
fn undo_after_raw_autosave_restores_original_bytes() -> TestResult {
    let (mut app, dir) = launch(UNFORMATTED_NOTE, false, false, 150)?;
    app.press_key("mod+e")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "文")?;
    app.wait(Duration::from_millis(300))?;
    assert_eq!(disk(&dir)?, format!("{UNFORMATTED_NOTE}文"));
    app.press_key("ctrl+z")?;
    assert_eq!(value(&app)?, UNFORMATTED_NOTE);
    app.press("label:阅读")?;
    app.wait_for("id:reading-pane")?;
    assert_eq!(disk(&dir)?, UNFORMATTED_NOTE);
    Ok(())
}

#[test]
fn explicit_save_formats_untouched_note() -> TestResult {
    let (mut app, dir) = editing(UNFORMATTED_NOTE)?;
    app.press_key("mod+s")?;
    let saved = disk(&dir)?;
    assert!(saved.contains("last-update: "));
    assert!(saved.ends_with("中 A"));
    assert_eq!(value(&app)?, saved);
    Ok(())
}

#[test]
fn leaving_split_saves_edits() -> TestResult {
    let (mut app, dir) = editing(UNFORMATTED_NOTE)?;
    app.press_key("mod+\\")?;
    app.wait_for("id:split-pane")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "文")?;
    app.press("label:阅读")?;
    app.wait_for("id:reading-pane")?;
    let saved = disk(&dir)?;
    assert!(saved.contains("last-update: "));
    assert!(saved.ends_with("中 A 文"));
    Ok(())
}

#[test]
fn closing_tab_saves_edits() -> TestResult {
    let (mut app, dir) = editing(UNFORMATTED_NOTE)?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "文")?;
    app.press_key("mod+w")?;
    let saved = disk(&dir)?;
    assert!(saved.contains("last-update: "));
    assert!(saved.ends_with("中 A 文"));
    assert!(!app.screen().matches(EDITOR)?);
    app.press_key("f1")?;
    app.type_text(QUERY, "格式化当前文档")?;
    app.press_key("enter")?;
    assert!(app.screen().matches(PALETTE)?);
    Ok(())
}

#[test]
fn palette_surface_and_touch_targets() -> TestResult {
    let (mut app, _dir) = launch("中A", true, false, 10000)?;
    let mut backgrounds = Vec::new();
    for _ in 0..2 {
        app.press("id:open-palette")?;
        let style = app
            .screen()
            .view_style("id:palette-surface")?
            .ok_or("missing palette surface")?;
        backgrounds.push(style.background_color.ok_or("missing palette background")?);
        assert_eq!(style.corner_radii, [Points(28.); 4]);
        assert_eq!(style.border_widths, [Points(1.); 4]);
        for target in ["id:open-palette", "label:关闭面板", "id:palette-mode-notes"] {
            let layout = app.screen().layout(target)?.ok_or(target)?;
            assert!(
                !layout.hidden
                    && !layout.clipped
                    && layout.bounds.size.width.0 >= 48.
                    && layout.bounds.size.height.0 >= 48.,
                "{target} {layout:?}"
            );
        }
        app.press("id:palette-mode-notes")?;
        assert_eq!(app.screen().input_text(QUERY)?, Some(""));
        app.press("label:关闭面板")?;
        app.press("label:切换深浅外观")?;
    }
    assert_ne!(backgrounds[0], backgrounds[1]);
    Ok(())
}
#[test]
fn shortcut_badge_and_secondary_conflict() -> TestResult {
    let (mut app, _dir) = editing("中A")?;
    app.press_key("mod+,")?;
    app.press("id:settings-Device")?;
    app.press("id:shortcut-formatDocument")?;
    app.press_key("ctrl+shift+p")?;
    app.press("label:关闭设置")?;
    app.press_key("mod+shift+p")?;
    assert_eq!(value(&app)?, "中 A");
    app.press_key("f1")?;
    app.type_text(QUERY, "格式化当前文档")?;
    app.wait_for("text:Ctrl+Shift+P")?;
    Ok(())
}
