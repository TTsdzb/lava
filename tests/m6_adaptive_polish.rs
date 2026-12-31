use lava_core::{config::DeviceConfig, index::vault_key};
use nsh_app_lava::{App, app_with_storage, platform::StoragePermissionStatus::*};
use nsh_core::{
    ViewKind,
    platform::{Idiom, Lifecycle, Os},
    prelude::{IntoElement, component},
};
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::TempDir;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn launch(data: &Path, width: f32, height: f32, root: Root) -> Test<Headless> {
    let mut environment = nsh_engine::Environment {
        os: if width >= 1200. {
            Os::Linux
        } else {
            Os::Android
        },
        idiom: if width >= 1200. {
            Idiom::Desktop
        } else {
            Idiom::Phone
        },
        reduce_motion: true,
        ..Default::default()
    };
    environment.safe_area.bottom = Points(24.);
    Ok(Headless::start(EngineConfig {
        environment,
        viewport: Size::new(Points(width), Points(height)),
        data_dir: Some(data.to_owned()),
        ..EngineConfig::new(root)
    })?)
}

fn fixture(width: f32, height: f32, notes: usize) -> Test<(Headless, TempDir)> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Notes");
    fs::create_dir_all(root.join("assets-tmp"))?;
    for i in 0..notes {
        fs::write(root.join(format!("note{i}.md")), format!("# 第 {i} 篇\n"))?;
    }
    let mut app = launch(&dir.path().join("device"), width, height, Root::of::<App>())?;
    app.on_open_dialog(vec![root])?;
    app.press("role:button[打开知识库]")?;
    Ok((app, dir))
}

fn touch(app: &Headless, selector: &str) -> Test {
    let layout = app.screen().layout(selector)?.ok_or(selector)?;
    let size = layout.bounds.size;
    assert!(
        !layout.hidden && !layout.clipped && size.width.0 >= 48. && size.height.0 >= 48.,
        "{selector}: {layout:?}"
    );
    Ok(())
}

fn iconless_tab(app: &Headless, selector: &str) -> Test {
    let id = app.screen().id(selector)?;
    let nodes = app.screen().layout_nodes();
    let mut stack = vec![id];
    let mut texts = 0;
    while let Some(parent) = stack.pop() {
        for child in nodes.iter().filter(|n| n.parent == parent) {
            assert!(
                matches!(child.kind, ViewKind::Text | ViewKind::View),
                "{selector} contains {:?}",
                child.kind
            );
            texts += usize::from(child.kind == ViewKind::Text);
            stack.push(child.id);
        }
    }
    assert_eq!(texts, 1);
    Ok(())
}

#[test]
fn four_tiers_preserve_the_note_and_split_preference() -> Test {
    let (mut app, _dir) = fixture(393., 852., 1)?;
    app.press("label:打开目录")?;
    assert!(!app.screen().matches("id:file-/assets-tmp")?);
    app.press("id:file-/note0.md")?;
    let fab = "id:mobile-edit-fab";
    touch(&app, fab)?;
    touch(&app, "id:mobile-search-btn")?;
    let b = app.screen().layout(fab)?.ok_or(fab)?.bounds;
    assert_eq!(b.size, Size::new(Points(56.), Points(56.)));
    assert!(
        b.origin.y.0 + 56. <= 852. - 24. && b.origin.x.0 > 300.,
        "{b:?}"
    );
    app.press(fab)?;
    app.wait_for("id:editor")?;
    app.back()?;
    app.press("id:mobile-search-btn")?;
    app.wait_for("id:global-search-input")?;
    app.back()?;
    app.set_viewport(Size::new(Points(720.), Points(900.)))?;
    touch(&app, "id:mobile-search-btn")?;
    app.wait_for("id:navigation-rail")?;
    assert!(!app.screen().matches("id:file-tree")?);
    app.press("label:文件")?;
    app.wait_for("id:file-tree")?;
    app.back()?;
    app.set_viewport(Size::new(Points(1194.), Points(834.)))?;
    touch(&app, "id:tablet-edit-fab")?;
    app.wait_for("id:file-tree")?;
    iconless_tab(&app, "id:tab-/note0.md")?;
    app.press("id:tablet-edit-fab")?;
    app.wait_for("id:editor")?;
    app.press("id:tablet-edit-fab")?;
    app.wait_for("id:reading-pane")?;
    app.press("label:分屏")?;
    app.wait_for("id:split-pane")?;
    assert!(!app.screen().matches("id:file-tree")?);
    app.set_viewport(Size::new(Points(720.), Points(900.)))?;
    app.wait_for("id:editor")?;
    assert!(!app.screen().matches("id:split-pane")?);
    app.set_viewport(Size::new(Points(1440.), Points(900.)))?;
    app.wait_for("id:split-pane")?;
    app.press("label:阅读")?;
    for target in [
        "id:file-tree",
        "id:reading-pane",
        "文档大纲",
        "label:跳转到 第 0 篇",
    ] {
        app.wait_for(target)?;
    }
    iconless_tab(&app, "id:tab-/note0.md")?;
    assert!(!app.screen().matches("id:tablet-edit-fab")?);
    Ok(())
}

#[test]
fn desktop_tab_strip_keeps_three_tabs_visible() -> Test {
    let (mut app, _dir) = fixture(1280., 820., 3)?;
    for i in 0..3 {
        app.press(&format!("id:file-/note{i}.md"))?;
        if i >= 1 {
            let menu = app
                .screen()
                .layout("id:tab-overflow-menu")?
                .ok_or("missing overflow menu")?;
            assert!(
                !menu.hidden
                    && !menu.clipped
                    && menu.bounds.size.width.0 > 0.
                    && menu.bounds.size.height.0 > 0.,
                "{menu:?}"
            );
        }
    }

    let screen = app.screen();
    let strip = screen.layout("id:tab-strip")?.ok_or("missing tab strip")?;
    let scroll = screen
        .layout("id:tab-scroll")?
        .ok_or("missing tab scroll")?;
    for layout in [&strip, &scroll] {
        let size = layout.bounds.size;
        assert!(
            !layout.hidden && !layout.clipped && size.width.0 > 250. && size.height.0 >= 32.,
            "{layout:?}"
        );
    }
    let left = scroll.bounds.origin.x.0;
    let right = left + scroll.bounds.size.width.0;
    for i in 0..3 {
        let selector = format!("id:tab-/note{i}.md");
        let tab = screen.layout(&selector)?.ok_or(selector.as_str())?;
        let bounds = tab.bounds;
        assert!(
            !tab.hidden
                && !tab.clipped
                && bounds.size.width.0 > 40.
                && bounds.size.height.0 >= 24.
                && bounds.origin.x.0 >= left
                && bounds.origin.x.0 + bounds.size.width.0 <= right,
            "{selector}: {tab:?}, scroll span {left}..{right}"
        );
    }
    Ok(())
}

#[test]
fn desktop_tab_hover_covers_title_and_close_button() -> Test {
    fn background(app: &Headless, selector: &str) -> Test<Option<u32>> {
        Ok(app
            .screen()
            .view_style(selector)?
            .ok_or(selector)?
            .background_color)
    }

    let (mut app, _dir) = fixture(1280., 820., 2)?;
    app.press("id:file-/note0.md")?;
    app.press("id:file-/note1.md")?;
    let pill = "id:tab-item-/note0.md";
    let title = "id:tab-/note0.md";
    let close = "label:关闭 note0.md";
    let screen = app.screen();
    assert!(screen.selected("id:tab-/note1.md")?);
    assert!(!screen.selected(title)?);
    let bounds = screen.layout(pill)?.ok_or(pill)?.bounds;
    for selector in [title, close] {
        let child = screen.layout(selector)?.ok_or(selector)?.bounds;
        assert!(
            !child.is_empty() && child.is_contained_within(&bounds),
            "{selector}: {child:?}, tab: {bounds:?}"
        );
    }

    assert_eq!(background(&app, pill)?, None);
    app.hover(title)?;
    let hover = background(&app, pill)?.ok_or("missing tab hover background")?;
    assert_eq!(background(&app, title)?, None);
    app.hover(close)?;
    assert_eq!(background(&app, pill)?, Some(hover));
    Ok(())
}

#[test]
fn desktop_tab_long_title_truncates_before_close_button() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Notes");
    fs::create_dir(&root)?;
    let long = "恋爱绮谭 -不存在的真相- 剧情分支.md";
    for name in [long, "a.md"] {
        fs::write(root.join(name), name)?;
    }
    let mut app = launch(&dir.path().join("device"), 1280., 820., Root::of::<App>())?;
    app.on_open_dialog(vec![root])?;
    app.press("role:button[打开知识库]")?;
    app.press(&format!("id:file-/{long}"))?;
    app.press("id:file-/a.md")?;
    let screen = app.screen();
    let bounds =
        |selector: &str| -> Test<_> { Ok(screen.layout(selector)?.ok_or(selector)?.bounds) };
    let tab = bounds(&format!("id:tab-/{long}"))?;
    let title_text = bounds(&format!("id:tab-title-/{long}"))?;
    let close = bounds(&format!("label:关闭 {long}"))?;
    assert!(tab.size.width.0 <= 180.5, "{tab:?}");
    assert!(
        !title_text.is_empty() && title_text.is_contained_within(&tab),
        "title: {title_text:?}, tab: {tab:?}"
    );
    assert!(
        title_text.origin.x.0 + title_text.size.width.0 <= close.origin.x.0 + 0.5,
        "title: {title_text:?}, close: {close:?}"
    );
    let short = bounds("id:tab-/a.md")?;
    assert!((40.0..120.0).contains(&short.size.width.0), "{short:?}");
    Ok(())
}

#[test]
fn middle_click_closes_the_target_tab_and_flushes_edits() -> Test {
    let (mut app, dir) = fixture(1280., 820., 2)?;
    app.press("id:file-/note0.md")?;
    app.press("id:file-/note1.md")?;
    app.press_button("id:tab-/note0.md", None, nsh_core::MouseButton::Right)?;
    assert!(app.screen().matches("id:tab-/note0.md")?);
    app.press_button("id:tab-/note0.md", None, nsh_core::MouseButton::Middle)?;
    assert!(!app.screen().matches("id:tab-/note0.md")?);
    assert!(app.screen().selected("id:tab-/note1.md")?);

    let note = dir.path().join("Notes/note1.md");
    app.press("label:编辑")?;
    app.type_text("id:editor", "draft")?;
    app.wait_for("id:dirty-/note1.md")?;
    assert!(!fs::read_to_string(&note)?.contains("draft"));
    app.press_button("id:tab-/note1.md", None, nsh_core::MouseButton::Middle)?;
    assert!(!app.screen().matches("id:tab-/note1.md")?);
    assert!(fs::read_to_string(note)?.contains("draft"));
    Ok(())
}

#[test]
fn overflow_switch_and_close_others() -> Test {
    let (mut app, _dir) = fixture(1440., 900., 6)?;
    for i in 0..6 {
        app.press(&format!("id:file-/note{i}.md"))?;
    }
    app.press("label:编辑")?;
    app.type_text("id:editor", "draft")?;
    app.wait_for("id:dirty-/note5.md")?;
    app.press("id:tab-overflow-menu")?;
    for i in 0..6 {
        app.wait_for(&format!("id:overflow-/note{i}.md"))?;
    }
    app.wait_for("note5.md · 未保存")?;
    assert_eq!(
        app.screen()
            .accessibility_state("id:overflow-/note5.md")?
            .checked,
        Some(nsh_core::Checked::True)
    );
    app.press("id:overflow-/note1.md")?;
    assert!(app.screen().selected("id:tab-/note1.md")?);
    app.press("id:tab-overflow-menu")?;
    app.press("关闭其他标签页")?;
    assert!(app.screen().selected("id:tab-/note1.md")?);
    assert!(!app.screen().matches("id:tab-overflow-menu")?);
    for i in [0, 2, 3, 4, 5] {
        assert!(!app.screen().matches(&format!("id:tab-/note{i}.md"))?);
    }
    Ok(())
}

fn create(app: &mut Headless, name: &str) -> Test {
    app.type_text("id:file-input", name)?;
    app.press("确定")?;
    app.wait_for("id:reading-pane")?;
    Ok(())
}

#[test]
fn empty_vault_and_no_open_tabs() -> Test {
    let (mut app, dir) = fixture(1440., 900., 0)?;
    app.wait_for("知识库还是空的")?;
    app.press("id:empty-vault-new-note")?;
    create(&mut app, "第一篇")?;
    assert!(dir.path().join("Notes/第一篇.md").is_file());
    app.press("label:关闭 第一篇.md")?;
    app.wait_for("未打开笔记")?;
    app.press("role:button[快速切换]")?;
    app.wait_for("id:palette-command")?;
    app.type_text("label:搜索笔记或命令", "第一篇")?;
    app.press_key("enter")?;
    app.wait_for("id:reading-pane")?;
    Ok(())
}

#[component]
fn DeniedApp() -> impl IntoElement {
    app_with_storage(|| NeedsAllFilesAccess, None)
}

#[test]
fn denied_private_vault_saves_and_reopens() -> Test {
    let dir = tempfile::tempdir()?;
    let mut app = launch(dir.path(), 393., 852., Root::of::<DeniedApp>())?;
    app.wait_for("id:android-permission-card")?;
    app.wait_for("访问共享笔记目录")?;
    for label in ["前往系统设置授权", "使用应用私有本地库"] {
        let selector = format!("role:button[{label}]");
        touch(&app, &selector)?;
        app.press(&selector)?;
    }
    let local = dir.path().join("vaults/local");
    app.wait_for("id:reading-pane")?;
    assert!(local.join("欢迎.md").is_file());
    app.press("label:打开目录")?;
    app.press("label:新建笔记")?;
    create(&mut app, "离线")?;
    app.press("id:mobile-edit-fab")?;
    app.type_text("id:editor", "保存到私有库")?;
    app.press("id:save-note")?;
    assert!(fs::read_to_string(local.join("离线.md"))?.contains("保存到私有库"));
    drop(app);
    let mut app = launch(dir.path(), 393., 852., Root::of::<DeniedApp>())?;
    app.wait_for("id:reading-pane")?;
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("保存到私有库"))
    );
    assert!(!app.screen().matches("id:android-permission-card")?);
    Ok(())
}

static LEGACY_GRANTED: AtomicBool = AtomicBool::new(false);
#[component]
fn LegacyApp() -> impl IntoElement {
    app_with_storage(
        || {
            if LEGACY_GRANTED.load(Ordering::Relaxed) {
                Granted
            } else {
                NeedsLegacyStorage
            }
        },
        nsh_core::data_dir().map(|p| p.join("shared")),
    )
}

#[test]
fn resume_rechecks_legacy_access() -> Test {
    let dir = tempfile::tempdir()?;
    let mut app = launch(dir.path(), 393., 852., Root::of::<LegacyApp>())?;
    app.wait_for("id:android-permission-card")?;
    app.set_environment("leave for settings", |e| {
        e.lifecycle = Lifecycle::Background
    })?;
    LEGACY_GRANTED.store(true, Ordering::Relaxed);
    app.set_environment("resume", |e| e.lifecycle = Lifecycle::Active)?;
    app.wait_for("欢迎使用 Lava")?;
    assert!(!app.screen().matches("id:android-permission-card")?);
    let root = dir.path().join("shared/Documents/Notes");
    fs::create_dir_all(&root)?;
    app.press("role:button[打开知识库]")?;
    app.wait_for("id:folder-browser")?;
    app.wait_for("label:Documents")?;
    app.press("label:Documents")?;
    app.wait_for("label:Notes")?;
    app.press("label:Notes")?;
    app.press("id:folder-browser >> role:button[打开知识库]")?;
    app.wait_for("知识库还是空的")?;
    assert_eq!(
        DeviceConfig::load(&dir.path().join("device.json"))?.last_vault_path,
        Some(root)
    );
    Ok(())
}

#[test]
fn first_frame_restores_vault_tabs_and_theme() -> Test {
    use lava_core::{config::VaultConfig, theme::RgbColor};
    use nsh_app_lava::ui::theme::m3_color_from_rgb;
    use nsh_m3::theme::{SchemeVariant, Theme};

    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Notes");
    fs::create_dir(&root)?;
    fs::write(root.join("a.md"), "# A")?;
    fs::write(root.join("b.md"), "# B")?;
    let seed = RgbColor::parse_hex("#123ABC").ok_or("invalid test seed")?;
    let mut vault = VaultConfig::default();
    vault.theme.monet_seed = seed.to_hex();
    vault.save_to_vault(&root, None)?;

    let mut device = DeviceConfig {
        last_vault_path: Some(root.clone()),
        ..Default::default()
    };
    let session = device.session_by_vault.entry(vault_key(&root)).or_default();
    session.open_tabs = vec!["/a.md".into(), "/b.md".into()];
    session.active_tab = Some("/a.md".into());
    device.save(&dir.path().join("device.json"))?;

    let mut app = launch(dir.path(), 1280., 820., Root::of::<App>())?;
    // Inspect only the first mount batch, before any later wake can restore the session.
    app.next_batch(nsh_testing::WAIT).ok_or("no first frame")?;
    let screen = app.screen();
    assert!(!screen.matches("id:welcome")?);
    assert!(screen.selected("id:tab-/a.md")?);
    assert!(screen.matches("id:tab-/b.md")?);
    let palette = Theme::from_seed(m3_color_from_rgb(seed), SchemeVariant::TonalSpot, 0.);
    assert_eq!(
        screen
            .view_style("id:file-tree")?
            .ok_or("missing file tree")?
            .background_color,
        Some(palette.light.surface_container_low.0)
    );
    Ok(())
}

#[test]
fn session_restore_filters_deleted_notes_and_remembers_backlinks() -> Test {
    let (mut app, dir) = fixture(1440., 900., 4)?;
    let root = dir.path().join("Notes");
    let data = dir.path().join("device");
    let file = data.join("device.json");
    for i in [0, 1, 2, 3, 1] {
        app.press(&format!("id:file-/note{i}.md"))?;
    }
    app.press("label:关闭 note2.md")?;
    app.press_key("mod+shift+b")?;
    let cfg = DeviceConfig::load(&file)?;
    assert_eq!(cfg.last_vault_path.as_ref(), Some(&root));
    assert_eq!(cfg.recent_vaults.as_slice(), std::slice::from_ref(&root));
    let session = &cfg.session_by_vault[&vault_key(&root)];
    assert_eq!(session.open_tabs, ["/note0.md", "/note1.md", "/note3.md"]);
    assert_eq!(session.active_tab.as_deref(), Some("/note1.md"));
    assert!(session.backlinks_panel_open);
    drop(app);
    fs::remove_file(root.join("note3.md"))?;
    let mut app = launch(&data, 1440., 900., Root::of::<App>())?;
    app.wait_for("id:backlinks-panel")?;
    assert!(app.screen().selected("id:tab-/note1.md")?);
    app.wait_for("id:tab-/note0.md")?;
    assert!(!app.screen().matches("id:tab-/note3.md")?);
    app.press("label:关闭侧栏")?;
    let cfg = DeviceConfig::load(&file)?;
    assert!(!cfg.session_by_vault[&vault_key(&root)].backlinks_panel_open);
    assert_eq!(cfg.recent_vaults.len(), 1);
    Ok(())
}

fn rename_folder(app: &mut Headless, path: &str, name: &str) -> Test {
    app.right_click(&format!("id:file-{path}"))?;
    app.press("重命名")?;
    app.clear("id:file-input")?;
    app.type_text("id:file-input", name)?;
    app.press("确定")?;
    Ok(())
}

#[test]
fn folder_expansion_starts_collapsed_persists_with_tabs_and_tracks_moves() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Notes");
    let data = dir.path().join("device");
    let file = data.join("device.json");
    fs::create_dir_all(root.join("notes/sub"))?;
    let key = vault_key(&root);
    fs::create_dir(root.join("archive"))?;
    fs::write(root.join("notes/a.md"), "# A")?;
    fs::write(root.join("notes/sub/b.md"), "# B")?;
    fs::write(root.join("archive/c.md"), "# C")?;
    fs::write(
        root.join(".lava.json"),
        r#"{"vault":{"useTrashOnDesktop":false}}"#,
    )?;
    let mut app = launch(&data, 1440., 900., Root::of::<App>())?;
    app.on_open_dialog(vec![root])?;
    app.press("role:button[打开知识库]")?;
    app.wait_for("id:file-/notes")?;
    app.wait_for("id:file-/archive")?;
    assert!(!app.screen().matches("id:file-/notes/a.md")?);
    assert!(!app.screen().matches("id:file-/archive/c.md")?);
    assert!(
        DeviceConfig::load(&file)?.session_by_vault[&key]
            .expanded_folders
            .is_empty()
    );

    app.press("id:file-/notes")?;
    app.press("id:file-/notes/a.md")?;
    let cfg = DeviceConfig::load(&file)?;
    let session = &cfg.session_by_vault[&key];
    assert_eq!(session.expanded_folders, ["/notes"]);
    assert_eq!(session.open_tabs, ["/notes/a.md"]);
    drop(app);

    let mut app = launch(&data, 1440., 900., Root::of::<App>())?;
    app.wait_for("id:file-/notes/a.md")?;
    assert!(app.screen().selected("id:tab-/notes/a.md")?);
    app.wait_for("id:file-/notes/sub")?;
    app.wait_for("id:file-/archive")?;
    assert!(!app.screen().matches("id:file-/notes/sub/b.md")?);
    assert!(!app.screen().matches("id:file-/archive/c.md")?);

    rename_folder(&mut app, "/notes", "docs")?;
    app.wait_for("id:file-/docs/a.md")?;
    let cfg = DeviceConfig::load(&file)?;
    let session = &cfg.session_by_vault[&key];
    assert_eq!(session.expanded_folders, ["/docs"]);
    assert_eq!(session.open_tabs, ["/docs/a.md"]);

    app.press("id:file-/docs/sub")?;
    app.wait_for("id:file-/docs/sub/b.md")?;
    assert_eq!(
        DeviceConfig::load(&file)?.session_by_vault[&key].expanded_folders,
        ["/docs", "/docs/sub"]
    );
    app.right_click("id:file-/docs")?;
    app.press("删除")?;
    app.press("确认删除")?;
    app.wait_for("已删除。")?;
    assert!(!app.screen().matches("id:file-/docs")?);
    let cfg = DeviceConfig::load(&file)?;
    let session = &cfg.session_by_vault[&key];
    assert!(session.expanded_folders.is_empty());
    assert!(session.open_tabs.is_empty());
    Ok(())
}

#[test]
fn restored_folders_are_pruned_and_renamed_by_path_segment() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Notes");
    fs::create_dir_all(root.join("notes/sub"))?;
    fs::create_dir(root.join("notes-extra"))?;
    fs::write(root.join("notes/sub/a.md"), "# A")?;
    fs::write(root.join("notes-extra/b.md"), "# B")?;
    let file = dir.path().join("device.json");
    let key = vault_key(&root);
    let mut cfg = DeviceConfig {
        last_vault_path: Some(root),
        ..Default::default()
    };
    cfg.session_by_vault
        .entry(key.clone())
        .or_default()
        .expanded_folders = [
        "/notes/sub",
        "/notes",
        "/notes-extra",
        "/notes/sub/a.md",
        "/missing",
        "../invalid",
        "/",
    ]
    .map(String::from)
    .into();
    cfg.save(&file)?;

    let mut app = launch(dir.path(), 1440., 900., Root::of::<App>())?;
    app.wait_for("id:file-/notes/sub/a.md")?;
    app.wait_for("id:file-/notes-extra/b.md")?;
    assert_eq!(
        DeviceConfig::load(&file)?.session_by_vault[&key].expanded_folders,
        ["/notes", "/notes-extra", "/notes/sub"]
    );
    rename_folder(&mut app, "/notes", "docs")?;
    app.wait_for("id:file-/docs/sub/a.md")?;
    app.wait_for("id:file-/notes-extra/b.md")?;
    assert_eq!(
        DeviceConfig::load(&file)?.session_by_vault[&key].expanded_folders,
        ["/docs", "/docs/sub", "/notes-extra"]
    );
    app.press("id:file-/docs/sub")?;
    assert_eq!(
        DeviceConfig::load(&file)?.session_by_vault[&key].expanded_folders,
        ["/docs", "/notes-extra"]
    );
    Ok(())
}

#[test]
fn recent_vaults_skip_missing_and_cap_at_eight() -> Test {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("device.json");
    let mut cfg = DeviceConfig::default();
    for i in 0..10 {
        let path = dir.path().join(i.to_string());
        fs::create_dir(&path)?;
        cfg.recent_vaults.push(path);
    }
    let missing = dir.path().join("removed");
    cfg.last_vault_path = Some(missing.clone());
    cfg.recent_vaults.insert(0, missing.clone());
    cfg.save(&file)?;
    let mut app = launch(dir.path(), 1440., 900., Root::of::<App>())?;
    app.wait_for("最近打开")?;
    assert!(!app.screen().shows(&missing.display().to_string()));
    let chosen = dir.path().join("4");
    app.press("id:recent-vault-4")?;
    app.wait_for("知识库还是空的")?;
    let cfg = DeviceConfig::load(&file)?;
    assert_eq!(cfg.recent_vaults.len(), 8);
    assert_eq!(cfg.recent_vaults[0], chosen);
    assert_eq!(
        cfg.recent_vaults.iter().filter(|p| **p == chosen).count(),
        1
    );
    Ok(())
}

#[test]
fn back_dismisses_one_layer_at_a_time() -> Test {
    let (mut app, _dir) = fixture(393., 852., 2)?;
    for i in 0..2 {
        app.press("label:打开目录")?;
        app.press(&format!("id:file-/note{i}.md"))?;
    }
    app.press("id:mobile-edit-fab")?;
    app.press("label:打开目录")?;
    app.press("label:全文搜索")?;
    app.wait_for("id:search-panel")?;
    app.press("label:打开设置")?;
    app.wait_for("id:settings-center")?;
    app.press("label:深浅外观模式")?;
    app.wait_for("label:返回设置")?;
    for (gone, next) in [
        ("label:返回设置", "id:settings-center"),
        ("id:settings-center", "id:search-panel"),
        ("id:search-panel", "id:file-tree"),
        ("id:file-tree", "id:editor"),
        ("id:editor", "第 1 篇"),
        ("第 1 篇", "第 0 篇"),
    ] {
        app.back()?;
        app.wait_for(next)?;
        assert!(!app.screen().matches(gone)?, "back left {gone}");
    }
    app.press_key("mod+f")?;
    app.wait_for("id:reading-find-input")?;
    app.back()?;
    assert!(!app.screen().matches("id:reading-find-input")?);
    Ok(())
}

#[test]
fn reduced_motion_theme_and_overlays() -> Test {
    let (mut app, _dir) = fixture(393., 852., 1)?;
    app.press("label:打开目录")?;
    app.press("id:file-/note0.md")?;
    for reduce in [false, true] {
        app.set_environment("motion preference", |env| env.reduce_motion = reduce)?;
        app.press("label:切换深浅外观")?;
        app.press("id:open-palette")?;
        app.wait_for("id:palette-command")?;
        app.back()?;
        assert!(!app.screen().matches("id:palette-command")?);
        app.press("id:mobile-edit-fab")?;
        app.back()?;
        app.wait_for("id:reading-pane")?;
    }
    Ok(())
}

#[test]
fn tablet_creation_and_backlinks_sheet() -> Test {
    let (mut app, dir) = fixture(1194., 834., 0)?;
    app.press("id:tablet-edit-fab")?;
    create(&mut app, "平板")?;
    assert!(dir.path().join("Notes/平板.md").is_file());
    for width in [1194., 720.] {
        app.set_viewport(Size::new(Points(width), Points(834.)))?;
        app.press("label:反链")?;
        app.wait_for("id:backlinks-panel")?;
        let bounds = app
            .screen()
            .layout("id:backlinks-panel")?
            .ok_or("missing sheet")?
            .bounds;
        assert!(bounds.origin.x.0 >= width - 321., "{bounds:?}");
        app.back()?;
        assert!(!app.screen().matches("id:backlinks-panel")?);
    }
    Ok(())
}

#[test]
fn switching_vaults_keeps_independent_sessions() -> Test {
    let (mut app, dir) = fixture(1440., 900., 2)?;
    let first = dir.path().join("Notes");
    let second = dir.path().join("Work");
    fs::create_dir(&second)?;
    fs::write(second.join("other.md"), "# 工作")?;
    app.press("id:file-/note1.md")?;
    for root in [&second, &first] {
        app.press_key("mod+,")?;
        app.press("id:settings-Vault")?;
        app.on_open_dialog(vec![root.clone()])?;
        app.press("label:切换知识库…")?;
        if root == &second {
            app.wait_for("未打开笔记")?;
            app.press("id:file-/other.md")?;
        }
    }
    app.wait_for("第 1 篇")?;
    assert!(!app.screen().matches("id:tab-/other.md")?);
    let cfg = DeviceConfig::load(&dir.path().join("device/device.json"))?;
    assert_eq!(cfg.session_by_vault.len(), 2);
    assert_eq!(cfg.recent_vaults, [first, second]);
    Ok(())
}
