use nsh_app_lava::App;
use nsh_core::{
    PasteEvent,
    platform::{Idiom, Os},
};
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::{fs, time::Duration};
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const EDITOR: &str = "id:editor";
fn launch(source: &str, mobile: bool, delay: u64) -> TestResult<(Headless, TempDir)> {
    let dir = tempfile::tempdir()?;
    fs::create_dir(dir.path().join("notes"))?;
    fs::write(dir.path().join("notes/note.md"), source)?;
    fs::write(dir.path().join("notes/other.md"), "# Other\n\nTarget")?;
    fs::write(
        dir.path().join(".lava.json"),
        format!(r#"{{"editor":{{"autoSaveDelayMs":{delay}}}}}"#),
    )?;
    let mut environment = nsh_engine::Environment::default();
    let (w, h) = if mobile {
        environment.os = Os::Android;
        environment.idiom = Idiom::Phone;
        (393., 852.)
    } else {
        environment.os = Os::Linux;
        environment.idiom = Idiom::Desktop;
        (1440., 900.)
    };
    environment.reduce_motion = true;
    let mut app = Headless::start(EngineConfig {
        environment,
        viewport: Size::new(Points(w), Points(h)),
        ..EngineConfig::new(Root::of::<App>())
    })
    .map_err(|e| e.to_string())?;
    app.on_open_dialog(vec![dir.path().to_path_buf()])?;
    app.press("role:button[打开知识库]")?;
    if mobile {
        app.press("label:打开目录")?
    }
    app.press("id:file-/notes")?;
    app.press("id:file-/notes/note.md")?;
    app.wait_for("id:reading-pane")?;
    app.press("label:编辑")?;
    app.wait_for(EDITOR)?;
    app.type_text(EDITOR, "")?;
    Ok((app, dir))
}
fn value(app: &Headless) -> TestResult<&str> {
    app.screen()
        .input_text(EDITOR)?
        .ok_or_else(|| "missing editor text".into())
}
fn disk(dir: &TempDir) -> std::io::Result<String> {
    fs::read_to_string(dir.path().join("notes/note.md"))
}

#[test]
fn edit_save_and_split_preview() -> TestResult {
    let (mut app, dir) = launch("# 中文😀", false, 10000)?;
    assert_eq!(value(&app)?, "# 中文😀");
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, " Live")?;
    app.wait_for("未保存")?;
    assert_eq!(disk(&dir)?, "# 中文😀");
    app.press_key("mod+s")?;
    app.wait_for("已保存")?;
    assert_eq!(disk(&dir)?, "# 中文😀 Live");
    app.press("label:分屏")?;
    app.wait_for("id:split-pane")?;
    app.wait_for("id:reading-pane")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, " preview")?;
    app.wait_for("text:中文😀 Live preview")?;
    app.press_key("mod+e")?;
    app.wait_for("text:中文😀 Live preview")?;
    assert!(!app.screen().matches(EDITOR)?);
    Ok(())
}
#[test]
fn latex_completion_and_snippet_stops() -> TestResult {
    let (mut app, _dir) = launch("中文😀 $", false, 10000)?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, r"\fr")?;
    app.wait_for(r"\frac")?;
    app.press_key("enter")?;
    assert_eq!(value(&app)?, r"中文😀 $\frac{a}{b}");
    app.type_text(EDITOR, "x")?;
    app.press_key("tab")?;
    app.type_text(EDITOR, "y")?;
    assert_eq!(value(&app)?, r"中文😀 $\frac{x}{y}");
    Ok(())
}
#[test]
fn url_paste_and_undo() -> TestResult {
    let (mut app, _dir) = launch("中文😀", false, 10000)?;
    app.press_key("mod+a")?;
    let mut paste = PasteEvent::default();
    paste.text = "https://example.org".into();
    app.paste(EDITOR, &paste)?;
    assert_eq!(value(&app)?, "[中文😀](https://example.org)");
    app.press_key("mod+z")?;
    assert_eq!(value(&app)?, "中文😀");
    Ok(())
}
#[test]
fn table_keys() -> TestResult {
    let text = "| a | b |\n| --- | --- |\n| 中文 | 😀 |";
    let (mut app, _dir) = launch(text, false, 10000)?;
    app.press_key("ctrl+end")?;
    app.press_key("tab")?;
    let text = "| a    | b  |\n| ---- | -- |\n| 中文 | 😀 |";
    assert_eq!(value(&app)?, format!("{text}\n|      |    |\n"));
    app.type_text(EDITOR, "新增")?;
    app.press_key("enter")?;
    assert_eq!(
        value(&app)?,
        format!("{text}\n| 新增     |    |\n|  |  |\n")
    );
    app.press_key("enter")?;
    assert_eq!(value(&app)?, format!("{text}\n| 新增     |    |\n\n\n"));
    Ok(())
}
#[test]
fn find_and_replace() -> TestResult {
    let (mut app, _dir) = launch("Hello hello 中文", false, 10000)?;
    app.press_key("mod+f")?;
    app.type_text("id:find-input", "hello")?;
    app.wait_for("0 / 2")?;
    app.press("label:下一处")?;
    app.wait_for("1 / 2")?;
    app.press("label:区分大小写")?;
    app.wait_for("0 / 1")?;
    app.press("label:区分大小写")?;
    app.press_key("mod+h")?;
    app.type_text("id:replace-input", "你好")?;
    app.press("label:全部替换")?;
    assert_eq!(value(&app)?, "你好 你好 中文");
    app.press("label:关闭查找")?;
    assert!(!app.screen().matches("id:find-input")?);
    Ok(())
}
#[test]
fn mobile_markdown_toolbar() -> TestResult {
    let (mut app, _dir) = launch("中文😀", true, 10000)?;
    app.wait_for("id:markdown-toolbar")?;
    assert_eq!(
        app.screen()
            .layout("id:markdown-toolbar")?
            .ok_or("missing markdown-toolbar")?
            .bounds
            .size
            .height
            .0,
        48.
    );
    for label in [
        "撤销",
        "重做",
        "标题",
        "加粗",
        "行内代码",
        "链接",
        "任务列表",
        "引用",
        "公式",
        "媒体链接",
        "缩进",
    ] {
        let size = app
            .screen()
            .layout(&format!("label:{label}"))?
            .ok_or(label)?
            .bounds
            .size;
        assert!(
            size.width.0 >= 48. && size.height.0 >= 48.,
            "{label} {size:?}"
        )
    }
    app.press_key("mod+a")?;
    app.press("label:加粗")?;
    assert_eq!(value(&app)?, "**中文😀**");
    app.press("label:撤销")?;
    assert_eq!(value(&app)?, "中文😀");
    app.press("label:重做")?;
    assert_eq!(value(&app)?, "**中文😀**");
    Ok(())
}
#[test]
fn saves_correct_tab_after_switch() -> TestResult {
    let (mut app, dir) = launch("one", false, 350)?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "!")?;
    app.press("id:file-/notes/other.md")?;
    assert_eq!(value(&app)?, "# Other\n\nTarget");
    app.wait(Duration::from_millis(450))?;
    assert_eq!(disk(&dir)?, "one!");
    app.press("label:标签页 · note.md")?;
    assert_eq!(value(&app)?, "one!");
    Ok(())
}

#[test]
fn composition_suspends_autosave() -> TestResult {
    let (mut app, dir) = launch("草稿", false, 300)?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "!")?;
    app.compose(EDITOR, "zhong")?;
    app.wait(Duration::from_millis(450))?;
    assert_eq!(disk(&dir)?, "草稿");
    app.compose(EDITOR, "")?;
    app.wait_for("已保存")?;
    assert_eq!(disk(&dir)?, "草稿!");
    Ok(())
}

#[test]
fn dirty_split_checkbox_keeps_edits_and_undo() -> TestResult {
    let (mut app, dir) = launch("- [ ] 任务", false, 10000)?;
    app.press_key("mod+\\")?;
    app.wait_for("id:split-pane")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "😀")?;
    app.wait_for("text:任务😀")?;
    app.press("label:任务 · 未完成")?;
    assert_eq!(value(&app)?, "- [x] 任务😀");
    assert_eq!(disk(&dir)?, "- [ ] 任务");
    app.type_text(EDITOR, "")?;
    app.press_key("mod+z")?;
    assert_eq!(value(&app)?, "- [ ] 任务😀");
    Ok(())
}

#[test]
fn definition_jump_after_emoji() -> TestResult {
    let (mut app, _dir) = launch("中文😀 [跳转](other.md#other)", false, 10000)?;
    app.press_key("ctrl+end")?;
    app.press_keys(&["left", "left", "f12"])?;
    app.wait_for("label:标签页 · other.md")?;
    assert_eq!(value(&app)?, "# Other\n\nTarget");
    Ok(())
}

#[test]
fn split_scroll_both_directions() -> TestResult {
    let source = (0..100)
        .map(|i| format!("## section-{i}\n\n"))
        .collect::<String>();
    let (mut app, _dir) = launch(&source, false, 10000)?;
    app.press("label:分屏")?;
    app.wait_for("id:reading-pane")?;
    app.type_text(EDITOR, "")?;
    app.press_key("ctrl+end")?;
    app.wait(Duration::from_millis(200))?;
    app.scroll("id:reading-pane", Points(-150.))?;
    app.wait(Duration::from_millis(200))?;
    app.scroll(EDITOR, Points(10.))?;
    Ok(())
}

#[test]
fn plain_enter_and_indent() -> TestResult {
    let (mut app, _dir) = launch("One", false, 10000)?;
    app.press_keys(&["ctrl+end", "enter", "tab"])?;
    let text = value(&app)?;
    assert!(text.starts_with("One\n ") || text == "One\n\t", "{text:?}");
    Ok(())
}

#[test]
fn resizable_split_tracks_ratio_and_theme() -> TestResult {
    let (mut app, _dir) = launch("# Markdown", false, 10000)?;
    app.press("label:分屏")?;
    let editor_width = |app: &Headless| -> TestResult<f32> {
        Ok(app
            .screen()
            .layout(EDITOR)?
            .ok_or("missing editor layout")?
            .bounds
            .size
            .width
            .0)
    };
    let initial = editor_width(&app)?;
    assert!(initial > 400.);
    app.drag(
        "label:调整编辑和预览宽度",
        nsh_core::Point::new(Points(80.), Points(0.)),
        Default::default(),
    )?;
    let resized = editor_width(&app)?;
    assert!(resized > initial + 50., "before {initial}, after {resized}");
    app.press("label:切换深浅外观")?;
    assert!((editor_width(&app)? - resized).abs() < 2.);
    app.press("label:阅读")?;
    app.press("label:分屏")?;
    let restored = editor_width(&app)?;
    assert!((restored - resized).abs() < 2., "{resized} to {restored}");
    Ok(())
}

#[test]
fn completion_triggers_with_native_auto_close() -> TestResult {
    for (s, typed, item, expected) in [
        ("> ", "[!ti", "tip", "> [!tip]"),
        (
            "[跳转]",
            "(/notes/ot",
            "/notes/other.md",
            "[跳转](/notes/other.md)",
        ),
        (
            "# Hello\n\n[索引]",
            "(#he",
            "#hello",
            "# Hello\n\n[索引](#hello)",
        ),
        ("", "~~~ru", "rust", "~~~rust"),
        ("", "```ru", "rust", "```rust"),
    ] {
        let (mut app, _dir) = launch(s, false, 10000)?;
        app.press_key("ctrl+end")?;
        app.type_text(EDITOR, typed)?;
        app.wait_for(item)?;
        app.press_key("tab")?;
        assert_eq!(value(&app)?, expected);
    }
    Ok(())
}

#[test]
fn external_change_keeps_unsaved_buffer() -> TestResult {
    let (mut app, dir) = launch("local", false, 10000)?;
    app.press_key("ctrl+end")?;
    app.type_text(EDITOR, "!")?;
    fs::write(dir.path().join("notes/note.md"), "external")?;
    app.press_key("mod+s")?;
    app.wait_for("未保存")?;
    assert_eq!(disk(&dir)?, "external");
    app.press_key("mod+w")?;
    assert_eq!(value(&app)?, "local!");
    Ok(())
}

#[test]
fn find_regex_previous_and_replace_one() -> TestResult {
    let (mut app, _dir) = launch("😀 n1 n2", false, 10000)?;
    app.press_key("mod+h")?;
    app.type_text("id:find-input", "n[0-9]")?;
    app.press("label:正则表达式")?;
    app.wait_for("0 / 2")?;
    app.press("label:下一处")?;
    app.press("label:上一处")?;
    app.wait_for("2 / 2")?;
    app.type_text("id:replace-input", "单次")?;
    app.press("label:替换")?;
    assert_eq!(value(&app)?, "😀 n1 单次");
    app.press_key("escape")?;
    assert!(!app.screen().matches("id:find-input")?);
    Ok(())
}

#[test]
fn clean_split_checkbox_writes_through_and_refreshes_editor() -> TestResult {
    let (mut app, dir) = launch("中文😀\n\n- [ ] 任务", false, 10000)?;
    app.press("label:分屏")?;
    app.press("label:任务 · 未完成")?;
    app.wait_for("已保存")?;
    assert_eq!(value(&app)?, "中文😀\n\n- [x] 任务");
    assert_eq!(value(&app)?, disk(&dir)?);
    Ok(())
}
