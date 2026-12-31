use lava_core::{
    mermaid::{DiagramRenderer, DiagramTheme, MermaidRsRenderer},
    theme::RgbColor,
};
use nsh_app_lava::App;
use nsh_core::{
    ViewKind,
    platform::{Idiom, Os},
    svg::rasterize,
};
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::{fs, path::Path};
use tempfile::TempDir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const SOURCE: &str = "# Lava 阅读\n\n> [!tip]+ 提示卡片\n> 展开的内容\n\n> [!warning]- 警告卡片\n> 隐藏的内容\n\n- [ ] 完成任务\n- [/] 进行任务\n- [-] 取消任务\n\n||黑幕内容||\n\n==高亮==\n\n[下一篇](/notes/target.md)\n\n~~~rust\nfn main() {}\n~~~\n\n~~~mermaid\nflowchart LR\n A --> B\n~~~\n";
fn temp_vault() -> std::io::Result<TempDir> {
    let dir = tempfile::tempdir()?;
    let r = dir.path();
    for name in ["notes", "assets", "assets-tmp", "notes/sub"] {
        fs::create_dir(r.join(name))?;
    }
    for (name, s) in [
        ("notes/start.md", SOURCE),
        ("notes/target.md", "# 目标笔记\n\n已经到达"),
        ("notes/sub/later.md", "[返回](../target.md#标题)"),
        ("assets/image.png", ""),
    ] {
        fs::write(r.join(name), s)?;
    }
    Ok(dir)
}
fn launch(root: &Path, mobile: bool) -> Result<Headless, String> {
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
    app.on_open_dialog(vec![root.to_owned()])?;
    app.press("role:button[打开知识库]")?;
    if mobile {
        app.press("label:打开目录")?;
    }
    app.wait_for("id:file-tree")?;
    app.press("id:file-/notes")?;
    Ok(app)
}
fn reading(mobile: bool) -> TestResult {
    let dir = temp_vault()?;
    fs::write(dir.path().join("assets-tmp/video.mp4"), "")?;
    let mut app = launch(dir.path(), mobile)?;
    app.wait_for("assets-tmp · 1 项待压缩")?;
    assert!(!app.screen().matches("id:file-/assets-tmp")?);
    app.press("id:file-/notes/sub")?;
    for label in ["notes", "assets", "start.md", "target.md", "later.md"] {
        app.wait_for(label)?;
    }
    app.press("id:file-/notes/sub")?;
    assert!(!app.screen().shows("later.md"));
    app.press("id:file-/notes/sub")?;
    app.wait_for("later.md")?;
    app.press("id:file-/notes/start.md")?;
    app.wait_for("展开的内容")?;
    assert!(!app.screen().shows("隐藏的内容"));
    app.press("提示卡片")?;
    assert!(!app.screen().shows("展开的内容"));
    app.press("提示卡片")?;
    app.wait_for("展开的内容")?;
    app.press("警告卡片")?;
    app.wait_for("隐藏的内容")?;
    app.press("警告卡片")?;
    assert!(!app.screen().shows("隐藏的内容"));
    for state in ["未完成", "进行中", "已取消"] {
        app.wait_for(&format!("label:任务 · {state}"))?;
    }
    app.press("label:任务 · 未完成")?;
    app.wait_for("label:任务 · 已完成")?;
    assert_eq!(
        fs::read_to_string(dir.path().join("notes/start.md"))?,
        SOURCE.replacen("[ ]", "[x]", 1)
    );
    assert!(!app.screen().shows("黑幕内容"));
    app.press("label:点击显示黑幕内容")?;
    app.wait_for("text:黑幕内容")?;
    app.wait_for("高亮")?;
    app.press("下一篇")?;
    app.wait_for("已经到达")?;
    if !mobile {
        app.wait_for("label:标签页 · target.md")?;
    }
    app.press("label:后退")?;
    app.wait_for("text:黑幕内容")?;
    app.press("label:前进")?;
    app.wait_for("已经到达")?;
    Ok(())
}
#[test]
fn desktop_reading() -> TestResult {
    reading(false)
}
#[test]
fn mobile_reading() -> TestResult {
    reading(true)
}

#[test]
fn rename_updates_tabs_and_referencing_files() -> TestResult {
    let dir = temp_vault()?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/target.md")?;
    app.press("label:更多操作 · /notes/target.md")?;
    app.press("重命名")?;
    app.clear("id:file-input")?;
    app.type_text("id:file-input", "renamed.md")?;
    app.press("确定")?;
    app.wait_for("label:标签页 · renamed.md")?;
    app.wait_for("已移动/重命名并更新 2 处库内链接")?;
    assert_eq!(
        fs::read_to_string(dir.path().join("notes/start.md"))?,
        SOURCE.replace("target.md", "renamed.md")
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("notes/sub/later.md"))?,
        "[返回](/notes/renamed.md#标题)"
    );
    Ok(())
}

#[test]
fn create_move_confirm_and_delete_from_tree() -> TestResult {
    let dir = temp_vault()?;
    fs::write(
        dir.path().join(".lava.json"),
        r#"{"vault":{"useTrashOnDesktop":false}}"#,
    )?;
    let mut app = launch(dir.path(), false)?;
    app.press("label:新建文件夹")?;
    app.type_text("id:file-input", "drafts")?;
    app.press("确定")?;
    app.wait_for("drafts")?;
    app.right_click("id:file-/drafts")?;
    app.press("role:menuitem[新建文件夹]")?;
    app.type_text("id:file-input", "ideas")?;
    app.press("确定")?;
    app.wait_for("id:file-/drafts/ideas")?;
    app.press("id:file-/drafts")?;
    assert!(!app.screen().matches("id:file-/drafts/ideas")?);
    app.right_click("id:file-/drafts")?;
    app.press("role:menuitem[新建笔记]")?;
    app.type_text("id:file-input", "draft")?;
    app.press("确定")?;
    app.wait_for("label:标签页 · draft.md")?;
    assert!(dir.path().join("drafts/draft.md").is_file());
    app.right_click("id:file-/drafts/draft.md")?;
    app.press("移动")?;
    app.clear("id:file-input")?;
    app.type_text("id:file-input", "/notes/finished.md")?;
    app.press("确定")?;
    app.wait_for("label:标签页 · finished.md")?;
    app.right_click("id:file-/notes/finished.md")?;
    app.press("删除")?;
    app.press("取消")?;
    assert!(dir.path().join("notes/finished.md").exists());
    app.right_click("id:file-/notes/finished.md")?;
    app.press("删除")?;
    app.press("确认删除")?;
    app.wait_for("已删除。")?;
    assert!(!dir.path().join("notes/finished.md").exists());
    assert!(!app.screen().shows("finished.md"));
    Ok(())
}

#[test]
fn checkbox_picker_and_external_changes() -> TestResult {
    let dir = temp_vault()?;
    let file = dir.path().join("notes/start.md");
    fs::write(&file, "- [ ] 未结束")?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/start.md")?;
    app.press("label:切换任务状态")?;
    for label in [
        "未完成",
        "已完成",
        "进行中",
        "已取消",
        "已转交",
        "已安排",
        "重要",
        "待确认",
        "已加星",
        "笔记",
        "信息",
    ] {
        app.wait_for(&format!("text:{label}"))?;
    }
    app.press("已加星")?;
    app.wait_for("label:任务 · 已加星")?;
    assert_eq!(fs::read_to_string(&file)?, "- [*] 未结束");
    fs::write(&file, "- [ ] 外部更改")?;
    app.press("label:任务 · 已加星")?;
    app.wait_for("笔记已在外部更改，重新打开后再试。")?;
    assert_eq!(fs::read_to_string(&file)?, "- [ ] 外部更改");
    Ok(())
}

#[test]
fn code_clipboard_diagram_and_error_source() -> TestResult {
    let dir = temp_vault()?;
    fs::write(
        dir.path().join("notes/code.md"),
        "~~~rust\nfn main() {}\n~~~\n\n~~~mermaid\nflowchart LR\n A --> B\n~~~\n\n~~~mermaid\nnot a diagram\n~~~\n",
    )?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/code.md")?;
    app.wait_for("label:复制代码")?;
    app.press("label:复制代码")?;
    app.wait_for("已复制")?;
    assert_eq!(app.screen().clipboard(), Some("fn main() {}\n"));
    app.wait_for("label:放大图表")?;
    app.press("label:放大图表")?;
    app.wait_for("100%")?;
    app.press("label:放大")?;
    app.wait_for("125%")?;
    app.press("label:重置缩放")?;
    app.wait_for("100%")?;
    app.press("label:关闭灯箱")?;
    app.press("label:查看源码")?;
    app.wait_for("text:not a diagram")?;
    Ok(())
}

const DIAGRAM: &str = "flowchart LR\n  A[Markdown 源码] --> B[原生渲染]";

#[test]
fn mermaid_labels_change_rasterized_pixels() -> TestResult {
    let paper = RgbColor::parse_hex("#ffffff").ok_or("invalid background")?;
    let ink = RgbColor::parse_hex("#000000").ok_or("invalid foreground")?;
    let theme = DiagramTheme {
        is_dark: false,
        bg: paper,
        surface: paper,
        primary: ink,
        text: ink,
        border: ink,
        font_family: "Noto Sans CJK SC".into(),
    };
    let svg = MermaidRsRenderer.render_svg(DIAGRAM, &theme)?;
    assert!(svg.contains("Markdown 源码") && svg.contains("原生渲染"));
    // Keep geometry identical by stripping only the generated text elements.
    let mut without_text = svg.clone();
    while let Some(start) = without_text.find("<text ") {
        let end = without_text[start..]
            .find("</text>")
            .ok_or("unclosed SVG text")?;
        without_text.replace_range(start..start + end + "</text>".len(), "");
    }
    let labeled = rasterize(svg.as_bytes(), 800)?;
    let blank = rasterize(without_text.as_bytes(), 800)?;
    assert_eq!((labeled.width, labeled.height), (blank.width, blank.height));
    // Black text on white makes a single color channel sufficient for contrast.
    let (labeled, _) = labeled.pixels.as_chunks::<4>();
    let (blank, _) = blank.pixels.as_chunks::<4>();
    let changed = labeled
        .iter()
        .zip(blank)
        .filter(|(a, b)| a[0].abs_diff(b[0]) > 32)
        .count();
    assert!(changed > 100, "only {changed} visibly different pixels");
    Ok(())
}

fn assert_image_under(app: &Headless, selector: &str) -> TestResult {
    let screen = app.screen();
    for node in screen.layout_nodes() {
        if node.kind == ViewKind::Image
            && screen.matches(&format!("{selector} >> view:{}", node.id))?
        {
            return Ok(());
        }
    }
    Err(format!("missing image element under {selector}").into())
}

#[test]
fn mermaid_and_embedded_svg_use_images_in_reading_and_lightbox() -> TestResult {
    let dir = temp_vault()?;
    fs::write(
        dir.path().join("assets/label.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="40"><text y="24">标签</text></svg>"#,
    )?;
    fs::write(
        dir.path().join("notes/start.md"),
        format!("~~~mermaid\n{DIAGRAM}\n~~~\n\n![标签](/assets/label.svg)"),
    )?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/start.md")?;
    for button in ["label:放大图表", "label:查看图片 · 标签"] {
        app.wait_for(button)?;
        assert_image_under(&app, button)?;
        app.press(button)?;
        app.wait_for("label:图片查看器")?;
        assert_image_under(&app, "label:图片查看器")?;
        app.press("label:放大")?;
        app.wait_for("125%")?;
        assert_image_under(&app, "label:图片查看器")?;
        app.press("label:关闭灯箱")?;
    }
    Ok(())
}

fn image_vault(note: &str) -> Result<TempDir, Box<dyn std::error::Error>> {
    let dir = temp_vault()?;
    // Solid black 200 × 120 PNG.
    let (_, png) = nsh_core::image::decode_data_uri(
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAMgAAAB4AQAAAACf6YBGAAAAGklEQVRIx+3BgQAAAADDoPlTX+AIVQEAAHwDDDAAAcvAQmMAAAAASUVORK5CYII=",
    )?;
    fs::write(dir.path().join("assets/sample.png"), png)?;
    fs::write(dir.path().join("notes/start.md"), note)?;
    Ok(dir)
}

#[test]
fn lightbox_back_button_closes_viewer_on_desktop_and_mobile() -> TestResult {
    for mobile in [false, true] {
        let dir = image_vault("![示例](/assets/sample.png)")?;
        let mut app = launch(dir.path(), mobile)?;
        app.press("id:file-/notes/start.md")?;
        app.wait_for("label:查看图片 · 示例")?;
        app.press("label:查看图片 · 示例")?;
        app.wait_for("id:lightbox-bar")?;
        let screen = app.screen();
        let bar = screen
            .layout("id:lightbox-bar")?
            .ok_or("missing lightbox bar")?
            .bounds;
        let back = screen
            .layout("id:lightbox-back")?
            .ok_or("missing back button")?
            .bounds;
        let close = screen
            .layout("id:lightbox-close")?
            .ok_or("missing close button")?
            .bounds;
        assert!(!bar.is_empty());
        for button in [back, close] {
            assert!(
                !button.is_empty() && button.is_contained_within(&bar),
                "button: {button:?}, bar: {bar:?}"
            );
        }
        assert!(back.origin.x + back.size.width <= close.origin.x);
        app.press("id:lightbox-back")?;
        assert!(!app.screen().matches("id:lightbox-bar")?);
    }
    Ok(())
}

#[test]
fn list_item_continuation_image_renders_as_block_below_text() -> TestResult {
    let dir = image_vault(
        "- `char`: 存放着所有的搭档（包括觉醒）的立绘，其中也包含奇点异象的贴图
- `Default`: 存放着当客户端无法读取立绘、曲包封面等信息时使用的默认图片
- `Fonts`: 存放着客户端使用字体，可以自行变动
  ![Fonts 文件内的字体文件](/assets/sample.png)
- `img`: 存放着各类的客户端读取的图片文件，如各种样式的背景、note、长条图片
- `layouts`: 存放着一些零散的小贴图，也包含一些未使用、旧版本的贴图",
    )?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/start.md")?;
    let image = "label:查看图片 · Fonts 文件内的字体文件";
    let text = "text:/^Fonts/";
    app.wait_for(image)?;
    app.wait_for(text)?;
    let screen = app.screen();
    let bounds = screen.layout(image)?.ok_or(image)?.bounds;
    let text_bounds = screen.layout(text)?.ok_or(text)?.bounds;
    assert!(bounds.size.width.0 > 120., "{bounds:?}");
    assert!(
        bounds.origin.y.0 >= text_bounds.origin.y.0 + text_bounds.size.height.0 - 1.,
        "image: {bounds:?}, text: {text_bounds:?}"
    );
    app.press(image)?;
    app.wait_for("id:lightbox-bar")?;
    app.press("id:lightbox-back")?;
    assert!(!app.screen().matches("id:lightbox-bar")?);
    Ok(())
}

#[test]
fn media_gallery_and_playback_controls() -> TestResult {
    let dir = temp_vault()?;
    for name in ["b.png", "a.mp3", "a.mov"] {
        fs::write(dir.path().join("assets").join(name), "test")?;
    }
    fs::write(
        dir.path().join("notes/media.md"),
        "![图 A|160|center](/assets/image.png)\n\n![图 B|160](../assets/b.png)\n\n[录音](/assets/a.mp3)\n\n![片段](../assets/a.mov)\n",
    )?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/media.md")?;
    app.press("label:查看图片 · 图 A")?;
    app.wait_for("1 / 2")?;
    app.press("label:下一张")?;
    app.wait_for("2 / 2")?;
    app.wait_for("图 B   PNG · <1 KB")?;
    app.press_key("left")?;
    app.wait_for("1 / 2")?;
    app.press_key("escape")?;
    app.press("label:播放速度")?;
    app.wait_for("1.25×")?;
    app.wait_for("label:播放")?;
    app.wait_for("片段")?;
    app.press("id:file-/notes/start.md")?;
    app.wait_for("展开的内容")?;
    Ok(())
}

#[test]
fn responsive_layout_outline_history_and_modes() -> TestResult {
    let dir = temp_vault()?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/target.md")?;
    app.press("label:跳转到 目标笔记")?;
    assert!(app.screen().selected("label:跳转到 目标笔记")?);
    app.press("编辑")?;
    app.wait_for("id:editor")?;
    app.press("分屏")?;
    assert!(app.screen().selected("label:分屏")?);
    app.press("阅读")?;
    let color = app
        .screen()
        .view_style("id:file-tree")?
        .ok_or("missing file-tree")?
        .background_color;
    app.press("label:切换深浅外观")?;
    assert_ne!(
        app.screen()
            .view_style("id:file-tree")?
            .ok_or("missing file-tree")?
            .background_color,
        color
    );
    app.press("label:文件")?;
    assert!(!app.screen().matches("id:file-tree")?);
    app.press("label:文件")?;
    for w in [840., 1199., 1200., 393.] {
        app.set_viewport(Size::new(Points(w), Points(852.)))?;
        assert_eq!(app.screen().shows("文档大纲"), w >= 1200.);
        assert_eq!(app.screen().matches("id:file-tree")?, w >= 840.);
        app.wait_for("已经到达")?;
    }
    for label in ["打开目录", "后退", "前进", "切换深浅外观"] {
        let b = app
            .screen()
            .layout(&format!("label:{label}"))?
            .ok_or(label)?
            .bounds;
        assert!(
            b.size.width.0 >= 48. && b.size.height.0 >= 48.,
            "{label}: {b:?}"
        );
    }
    Ok(())
}

#[test]
fn relative_link_reveals_nested_heading_and_opens_only_supported_schemes() -> TestResult {
    let dir = temp_vault()?;
    fs::write(
        dir.path().join("notes/start.md"),
        "[外部](https://example.org)\n\n[禁止](file:///example.md)\n\n[折叠内的标题](./target.md#hello%20世界)",
    )?;
    fs::write(
        dir.path().join("notes/target.md"),
        format!(
            "# 目标\n\n{}> [!note]- 提示\n>\n> ## Hello 世界\n>\n> 隐藏正文\n",
            "段落\n\n".repeat(42)
        ),
    )?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/notes/start.md")?;
    app.press("外部")?;
    app.press("禁止")?;
    assert_eq!(app.screen().opened_urls(), ["https://example.org"]);
    app.press("折叠内的标题")?;
    app.wait_for("隐藏正文")?;
    assert!(app.screen().selected("label:跳转到 Hello 世界")?);
    app.scroll("id:reading-pane", Points(-4000.))?;
    app.clear_commands();
    app.press("label:跳转到 Hello 世界")?;
    app.wait_until(
        "nested heading visible",
        std::time::Duration::from_secs(5),
        |screen| {
            screen
                .commands()
                .iter()
                .any(|(_, cmd)| matches!(cmd, nsh_core::Command::ScrollTo { y, .. } if y.0 > 0.))
                && screen
                    .layout("text:隐藏正文")
                    .ok()
                    .flatten()
                    .is_some_and(|row| !row.clipped && !row.hidden)
        },
    )?;
    Ok(())
}

#[test]
fn rapid_theme_and_note_switches_release_async_cards() -> TestResult {
    let dir = temp_vault()?;
    fs::write(dir.path().join("assets/audio.mp3"), "test")?;
    fs::write(
        dir.path().join("notes/busy.md"),
        "~~~rust\nfn main() {}\n~~~\n\n~~~mermaid\nflowchart LR\n A --> B\n~~~\n\n[录音](/assets/audio.mp3)\n\n![图](/assets/image.png)",
    )?;
    let mut app = launch(dir.path(), false)?;
    for _ in 0..2 {
        app.press("id:file-/notes/busy.md")?;
        app.wait_for("label:播放")?;
        app.press("label:播放")?;
        app.press("label:切换深浅外观")?;
        app.press("label:切换深浅外观")?;
        app.press("id:file-/notes/target.md")?;
        app.wait_for("已经到达")?;
        assert!(!app.screen().matches("label:复制代码")?);
    }
    app.press("id:file-/notes/busy.md")?;
    app.wait_for("label:复制代码")?;
    app.wait_for("label:放大图表")?;
    Ok(())
}

#[test]
fn tree_icons_and_labels_align_across_levels() -> TestResult {
    let dir = temp_vault()?;
    fs::write(dir.path().join("root.md"), "# Root")?;
    let mut app = launch(dir.path(), false)?;
    app.wait_for("id:tree-icon-/root.md")?;
    app.press("id:file-/notes/sub")?;
    let x = |selector: &str| -> Result<f32, String> {
        Ok(app
            .screen()
            .layout(selector)?
            .ok_or(selector)?
            .bounds
            .origin
            .x
            .0)
    };
    let root = x("id:tree-icon-/root.md")?;
    let folder = x("id:tree-icon-/notes")?;
    let child = x("id:tree-icon-/notes/start.md")?;
    let folder_label = x("id:tree-label-/notes")?;
    let child_label = x("id:tree-label-/notes/start.md")?;
    assert!((root - x("id:file-/root.md")? - 8.).abs() <= 1.);
    assert!((folder - child).abs() <= 1.);
    assert!((folder_label - child_label).abs() <= 1.);
    assert!((child_label - child - 26.).abs() <= 1.);
    assert!((child - root - 20.).abs() <= 1.);
    assert!((x("id:tree-chevron-/notes/sub")? - child).abs() <= 1.);
    assert!((x("id:tree-icon-/notes/sub/later.md")? - child - 20.).abs() <= 1.);
    Ok(())
}

#[test]
fn outline_separates_header_and_truncates_indented_headings() -> TestResult {
    let dir = temp_vault()?;
    let long = "这是一个很长的三级标题用于验证文档大纲中的标题会保持单行并在末尾显示省略号";
    fs::write(
        dir.path().join("outline.md"),
        format!("# Intro\n\n## Details\n\n### {long}\n"),
    )?;
    let mut app = launch(dir.path(), false)?;
    app.press("id:file-/outline.md")?;
    let h3_id = format!("id:outline-label-{long}");
    app.wait_for(&h3_id)?;
    let bounds = |selector: &str| -> Result<_, String> {
        Ok(app.screen().layout(selector)?.ok_or(selector)?.bounds)
    };
    let header = bounds("text:文档大纲")?;
    let divider = bounds("id:outline-divider")?;
    let h1 = bounds("id:outline-label-intro")?;
    let h2 = bounds("id:outline-label-details")?;
    let h3 = bounds(&h3_id)?;
    assert_eq!(bounds("id:outline-panel")?.size.width, Points(240.));
    assert_eq!(divider.size.height, Points(1.));
    assert!(header.origin.y + header.size.height <= divider.origin.y);
    assert!(divider.origin.y + divider.size.height <= h1.origin.y);
    assert!((h2.origin.x.0 - h1.origin.x.0 - 20.).abs() <= 1.);
    assert!((h3.origin.x.0 - h2.origin.x.0 - 20.).abs() <= 1.);
    assert!((h3.size.height.0 - h2.size.height.0).abs() <= 1., "{h3:?}");
    assert!(h3.origin.x + h3.size.width <= divider.origin.x + divider.size.width);
    let title = app
        .screen()
        .span_style("id:outline-header >> text:文档大纲")?;
    assert_eq!((title.font_size, title.font_weight), (Points(16.), 500));
    assert_eq!(
        app.screen()
            .span_style("id:outline-label-intro >> text:Intro")?
            .font_weight,
        500
    );
    let inactive = app
        .screen()
        .span_style("id:outline-label-details >> text:Details")?;
    assert_eq!(inactive.font_weight, 400);
    let row = "label:跳转到 Details";
    app.press(row)?;
    assert!(app.screen().selected(row)?);
    assert_ne!(
        app.screen()
            .span_style("id:outline-label-details >> text:Details")?
            .color,
        inactive.color
    );
    assert!(
        app.screen()
            .view_style(row)?
            .ok_or(row)?
            .background_color
            .is_some()
    );
    Ok(())
}
