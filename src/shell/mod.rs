mod tabs;
use crate::{
    features::{
        backlinks, conflict, editor,
        files::Files,
        media,
        palette::{Palette, binding},
        search::{self, Navigation, Panel},
        settings, split,
    },
    store::{ThemeStore, VaultStore, WorkspaceMode, WorkspaceStore},
    ui::{
        controls::*,
        doc_render,
        icons::{LavaIcon, lava_icon},
        theme::*,
    },
};
use lava_core::{
    commands::{CommandId, CommandRegistry},
    config::{AppearanceMode, TextWrapMode},
};
use nsh_core::keymap::Keystroke;
use nsh_core::prelude::*;
use nsh_m3::theme::TypographyToken;

pub fn workspace(vault: VaultStore, theme: ThemeStore) -> AnyElement {
    let ws = vault.workspace();
    let nav = Navigation::new(vault);
    let files = Files::new(vault, nav);
    let sidebar = nav.sidebar;
    let wide = computed(|| WindowClass::current().wide());
    let palette = Palette::new(vault);
    let execute = move |id: CommandId| {
        use CommandId::*;
        match id {
            VaultOpen => vault.choose_folder(),
            NoteNew => files.new_note(),
            NoteSave => ws.save_active_note(),
            PaletteOpen => palette.open(true),
            SwitcherOpen => palette.open(false),
            SettingsOpen => settings::open(nav),
            ShortcutsOpen => nav.settings.set(Some(settings::Page::Shortcuts)),
            ToggleMode => toggle_edit(ws),
            ToggleSplit => {
                if wide.get() && ws.active_tab().is_some() {
                    ws.set_mode(if ws.mode() == WorkspaceMode::Split {
                        WorkspaceMode::Edit
                    } else {
                        WorkspaceMode::Split
                    })
                }
            }
            ToggleSidebar => {
                if wide.get() {
                    sidebar.update(|v| *v = !*v)
                } else {
                    files.open_drawer()
                }
            }
            ToggleAppearance => toggle_appearance(vault),
            TabClose => {
                if let Some(path) = ws.active_tab() {
                    ws.close_tab(&path)
                }
            }
            TabNext => {
                let tabs = ws.tabs();
                if let Some(i) = tabs
                    .iter()
                    .position(|t| Some(&t.path) == ws.active_tab().as_ref())
                    && tabs.len() > 1
                {
                    ws.open_note(tabs[(i + 1) % tabs.len()].path.clone())
                }
            }
            HistoryBack => ws.go_back(),
            HistoryForward => ws.go_forward(),
            FormatDocument
            | FormatDprintOnly
            | FormatCjkSpacing
            | FormatCjkPunctuation
            | FormatTable
            | FrontmatterTouchLastUpdate => ws.run_format(id),
            ToggleFormatOnSave => {
                let on = !vault.vault_config().formatting.format_on_save;
                if vault.update_vault_config(|cfg| cfg.formatting.format_on_save = on) {
                    ws.toast(if on {
                        "已开启保存时自动格式化。"
                    } else {
                        "已关闭保存时自动格式化。"
                    })
                }
            }
            CycleTextWrap => {
                use TextWrapMode::*;
                let (mode, label) = match vault.vault_config().formatting.dprint.text_wrap {
                    Maintain => (Always, "自动折行"),
                    Always => (Never, "不折行"),
                    Never => (Maintain, "保持原样"),
                };
                if vault.update_vault_config(|cfg| cfg.formatting.dprint.text_wrap = mode) {
                    ws.toast(format!("段落换行 · {label}"))
                }
            }
            SearchFind if ws.mode() == WorkspaceMode::Reading => {
                vault.search().reading_find_open.set(true)
            }
            SearchFind | SearchReplace => ws.find(id == SearchReplace),
            SearchGlobal => nav.open(Panel::Search),
            MediaInsert => vault.media().pick(),
            MediaScanOrphans => vault.media().open_orphan_scanner(),
            MediaScanAssetsTmp =>
            {
                #[cfg(not(target_os = "android"))]
                vault.media().scan_assets_tmp()
            }
            ToggleBacklinks => nav.open(Panel::Backlinks),
        }
    };
    // Each effect execution owns its registrations. The preceding bindings
    // are disposed before updated device shortcuts are installed.
    effect(move || {
        let mut used = std::collections::HashSet::new();
        for cmd in CommandRegistry.all() {
            if cmd.id == CommandId::SearchReplace
                || (cmd.id == CommandId::SearchFind && ws.mode() != WorkspaceMode::Reading)
            {
                continue;
            }
            if let Some(key) = binding(vault, cmd)
                && let Ok(stroke) = Keystroke::parse_with(&key, apple_keys())
                && used.insert(stroke)
            {
                shortcut(&key, move || execute(cmd.id))
            }
        }
        let secondary = "mod+shift+p";
        if let Ok(stroke) = Keystroke::parse_with(secondary, apple_keys())
            && !used.contains(&stroke)
        {
            shortcut(secondary, move || palette.open(true))
        }
    });
    on_back_press(move || {
        let search = vault.search();
        let media = vault.media().state;
        if ws.lightbox().is_some() {
            ws.close_lightbox();
        } else if search.conflict.get().is_some() {
            search.conflict.set(None);
        } else if media.picker_open.get() {
            media.picker_open.set(false);
        } else if media.orphan_open.get() {
            media.orphan_open.set(false);
        } else if nav.settings.get().is_some() {
            settings::back(nav);
        } else if palette.is_open() {
            palette.close();
        } else if !wide.get() && nav.panel.get() != Panel::Files {
            nav.close();
        } else if !wide.get() && nav.drawer.get() {
            nav.drawer.set(false);
        } else if search.reading_find_open.get() {
            search.close_find();
        } else if ws.mode() != WorkspaceMode::Reading {
            ws.set_mode(WorkspaceMode::Reading);
        } else if ws.can_back() {
            ws.go_back();
        } else {
            return false;
        }
        true
    });
    view()
        .flex_1()
        .bg(surface)
        .p_safe_area()
        .text_color(on_surface)
        .child(
            when(wide, move || desktop_bar(vault, files, palette))
                .otherwise(move || mobile_bar(vault, files, palette, nav)),
        )
        .child(when(move || !wide.get(), move || conflict::badge(vault)))
        .child(media::ffmpeg_banner(vault.media()))
        .child(
            view()
                .flex_row()
                .flex_1()
                .child(when(
                    || WindowClass::current() != WindowClass::Compact,
                    move || rail(nav, ws, files),
                ))
                .child(when(
                    move || {
                        wide.get()
                            && sidebar.get()
                            && !(nav.panel.get() != Panel::Search
                                && ws.mode() == WorkspaceMode::Split
                                && WindowClass::current() == WindowClass::Expanded)
                    },
                    move || {
                        dynamic(move || match nav.panel.get() {
                            Panel::Files | Panel::Backlinks => {
                                view().w(px(256.)).child(files.tree()).into_element()
                            }
                            Panel::Search => view()
                                .w(px(312.))
                                .child(search::panel(vault, nav))
                                .into_element(),
                        })
                    },
                ))
                .child(dynamic(move || {
                    if ws.active_tab().is_none() {
                        return empty_reader(vault, files, palette);
                    }
                    match ws.mode() {
                        WorkspaceMode::Edit => editor::source_pane(vault, None),
                        WorkspaceMode::Split => split::split_pane(vault, theme),
                        WorkspaceMode::Reading => view()
                            .flex_1()
                            .child(search::find_bar(vault))
                            .child(doc_render::reading_pane(vault, theme))
                            .child(when(
                                || WindowClass::current() == WindowClass::Compact,
                                move || {
                                    // The outer workspace already applies all safe area insets.
                                    edit_fab("mobile-edit-fab", "编辑", move || {
                                        ws.set_mode(WorkspaceMode::Edit)
                                    })
                                    .absolute()
                                    .right(px(16.))
                                    .bottom(px(16.))
                                },
                            ))
                            .into_element(),
                    }
                }))
                .child(when(
                    || WindowClass::current() == WindowClass::Large,
                    move || {
                        dynamic(move || {
                            if nav.panel.get() == Panel::Backlinks {
                                Some(
                                    view()
                                        .w(px(268.))
                                        .child(backlinks::panel(vault, nav))
                                        .into_element(),
                                )
                            } else if ws.mode() != WorkspaceMode::Split {
                                Some(outline_panel(ws))
                            } else {
                                None
                            }
                        })
                    },
                )),
        )
        .child(when(
            move || ws.status_toast().is_some(),
            move || {
                view()
                    .flex_row()
                    .px_3()
                    .items_center()
                    .bg(inverse_surface)
                    .text_color(inverse_on_surface)
                    .child(
                        text(move || ws.status_toast().unwrap_or_default())
                            .flex_1()
                            .text_sm(),
                    )
                    .child(icon_action("关闭提示", LavaIcon::Close, move || {
                        ws.dismiss()
                    }))
            },
        ))
        .child(when(move || !wide.get(), move || files.sheet()))
        .child(nav.mobile(vault))
        .child(palette.dialogs(execute))
        .child(settings::dialog(vault, nav))
        .child(files.dialogs())
        .child(media::orphan_cleanup_dialog(vault.media()))
        .child(media::picker(vault.media()))
        .child(conflict::dialog(vault))
        .child(doc_render::lightbox(ws))
        .into_element()
}

fn toggle_appearance(vault: VaultStore) {
    let mode = if dark() {
        AppearanceMode::Light
    } else {
        AppearanceMode::Dark
    };
    if vault.update_vault_config(|cfg| cfg.theme.appearance = mode) {
        vault.workspace().toast(if mode == AppearanceMode::Dark {
            "已切换到深色外观。"
        } else {
            "已切换到浅色外观。"
        })
    }
}
fn theme_toggle(vault: VaultStore) -> AnyElement {
    dynamic(move || {
        icon_action(
            "切换深浅外观",
            if dark() {
                LavaIcon::Sun
            } else {
                LavaIcon::Moon
            },
            move || toggle_appearance(vault),
        )
    })
}
fn history(ws: WorkspaceStore) -> AnyElement {
    view()
        .flex_row()
        .flex_shrink(0.)
        .child(
            icon_action("后退", LavaIcon::Back, move || ws.go_back())
                .disabled(move || !ws.can_back())
                .disabled_style(|s| s.opacity(0.38)),
        )
        .child(
            icon_action("前进", LavaIcon::Forward, move || ws.go_forward())
                .disabled(move || !ws.can_forward())
                .disabled_style(|s| s.opacity(0.38)),
        )
        .into_element()
}
fn desktop_bar(vault: VaultStore, files: Files, palette: Palette) -> AnyElement {
    let ws = vault.workspace();
    nsh_base::title_bar()
        .h(|| px(TITLE_BAR_HEIGHT.max(target_size().0)))
        .bg(surface_container_low)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(history(ws))
                .child(tabs::strip(ws))
                .child(
                    view()
                        .flex_shrink(0.)
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icon_action("新建标签页", LavaIcon::Plus, move || {
                            files.new_note()
                        }))
                        .child(save_status(ws))
                        .child(mode_switch(ws))
                        .child(conflict::badge(vault))
                        .child(palette.button())
                        .child(theme_toggle(vault)),
                ),
        )
        .into_element()
}

fn mode_switch(ws: WorkspaceStore) -> AnyElement {
    use WorkspaceMode::*;
    view()
        .flex_row()
        .bg(surface_container_high)
        .rounded_full()
        .children(
            [(Reading, "阅读"), (Edit, "编辑"), (Split, "分屏")].map(|(mode, name)| {
                let selected = move || ws.mode() == mode;
                row_button(name)
                    .selected(selected)
                    .justify_center()
                    .px_3()
                    .rounded_full()
                    .style_when(selected, |s| {
                        s.bg(primary_container).text_color(on_primary_container)
                    })
                    .disabled(move || ws.active_tab().is_none())
                    .on_press(move || ws.set_mode(mode))
                    .child(text(name).text_sm())
            }),
        )
        .into_element()
}
fn mobile_bar(vault: VaultStore, files: Files, palette: Palette, nav: Navigation) -> AnyElement {
    let ws = vault.workspace();
    view()
        .flex_row()
        .items_center()
        .px_2()
        .min_h(px(56.))
        .bg(surface_container_low)
        .child(icon_action("打开目录", LavaIcon::Menu, move || {
            files.open_drawer()
        }))
        .child(
            when(
                move || ws.mode() == WorkspaceMode::Reading,
                move || history(ws),
            )
            .otherwise(move || {
                icon_action("返回阅读", LavaIcon::Back, move || toggle_edit(ws))
            }),
        )
        .child(
            typography(
                move || {
                    ws.active_tab()
                        .and_then(|p| p.file_name().map(str::to_owned))
                        .unwrap_or_else(|| vault.tree().root_name.clone())
                },
                TypographyToken::TitleMedium,
            )
            .flex_1()
            .truncate(),
        )
        .child(when(
            move || ws.active_tab().is_some(),
            move || {
                when(
                    move || ws.mode() != WorkspaceMode::Reading,
                    move || save_status(ws),
                )
                .otherwise(move || {
                    when(
                        || WindowClass::current() == WindowClass::Medium,
                        move || icon_action("编辑", LavaIcon::Edit, move || toggle_edit(ws)),
                    )
                })
            },
        ))
        .child(
            icon_action("打开全文搜索", LavaIcon::Search, move || {
                nav.open(Panel::Search)
            })
            .test_id("mobile-search-btn"),
        )
        .child(palette.button())
        .child(theme_toggle(vault))
        .into_element()
}
fn rail(nav: Navigation, ws: WorkspaceStore, files: Files) -> AnyElement {
    view()
        .test_id("navigation-rail")
        .w(|| {
            px(if WindowClass::current() == WindowClass::Large {
                56.
            } else {
                80.
            })
        })
        .bg(surface_container)
        .items_center()
        .py_3()
        .gap_3()
        .child(when(
            || WindowClass::current() == WindowClass::Expanded,
            move || {
                edit_fab("tablet-edit-fab", "编辑或新建笔记", move || {
                    if ws.active_tab().is_some() {
                        toggle_edit(ws)
                    } else {
                        files.new_note()
                    }
                })
            },
        ))
        .children(
            [
                ("文件", LavaIcon::Folder),
                ("搜索", LavaIcon::Search),
                ("反链", LavaIcon::Backlinks),
                ("设置", LavaIcon::Settings),
            ]
            .map(|(label, icon)| {
                let panel = match icon {
                    LavaIcon::Search => Panel::Search,
                    LavaIcon::Backlinks => Panel::Backlinks,
                    _ => Panel::Files,
                };
                let selected = move || {
                    icon != LavaIcon::Settings
                        && nav.panel.get() == panel
                        && (panel == Panel::Backlinks
                            || if WindowClass::current().wide() {
                                nav.sidebar.get()
                            } else {
                                panel != Panel::Files || nav.drawer.get()
                            })
                };
                row_button(label)
                    .flex_col()
                    .justify_center()
                    .gap_1()
                    .size(px(56.))
                    .rounded_xl()
                    .selected(selected)
                    .style_when(selected, |s| {
                        s.bg(secondary_container).text_color(on_secondary_container)
                    })
                    .on_press(move || {
                        if icon == LavaIcon::Settings {
                            settings::open(nav)
                        } else if panel == Panel::Files && !WindowClass::current().wide() {
                            files.open_drawer()
                        } else {
                            nav.open(panel)
                        }
                    })
                    .child(lava_icon(icon, 22.))
                    .child(text(label).text_xs())
            }),
        )
        .into_element()
}

fn empty_reader(vault: VaultStore, files: Files, palette: Palette) -> AnyElement {
    let empty = vault.note_count() == 0;
    let (title, body) = if empty {
        (
            "知识库还是空的",
            "创建你的第一篇 Markdown 笔记，所有内容均以纯文本保存在本地。",
        )
    } else {
        ("未打开笔记", "从左侧目录选择笔记，或使用快速切换查找。")
    };
    let actions = view()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap_3()
        .child(empty_note_button(move || files.new_note()))
        .when(!empty, |v| {
            v.child(lava_outlined_button(
                "快速切换",
                LavaIcon::Search,
                move || palette.open(false),
            ))
        });
    scroll()
        .flex_1()
        .child(
            view()
                .p_6()
                .justify_center()
                .min_h(|| px((window().height.0 - 128.).max(0.)))
                .child(lava_empty_state(LavaIcon::BookOpen, title, body, actions)),
        )
        .into_element()
}

fn outline_panel(ws: WorkspaceStore) -> AnyElement {
    let headings = computed(move || ws.current().map(|t| t.preview_doc.headings.clone()));
    view()
        .test_id("outline-panel")
        .w(px(240.))
        .bg(surface_container_low)
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .child(lava_icon(LavaIcon::Outline, 16.).text_color(on_surface_variant))
                .child(
                    typography("文档大纲", TypographyToken::TitleMedium)
                        .test_id("outline-header")
                        .role(AccessibilityRole::Header),
                ),
        )
        .child(
            view()
                .test_id("outline-divider")
                .h(px(1.))
                .bg(outline_variant),
        )
        .child(scroll().flex_1().child(dynamic(move || {
            let headings = headings.get()?;
            Some(view().children(headings.iter().map(|heading| {
                let anchor = heading.anchor.clone();
                let target = anchor.clone();
                let active = move || ws.anchor().as_ref() == Some(&target);
                let depth = heading.level.saturating_sub(1).min(5);
                let token = if depth == 0 {
                    TypographyToken::LabelLarge
                } else {
                    TypographyToken::BodyMedium
                };
                row_button(format!("跳转到 {}", heading.text))
                    .w_full()
                    .justify_start()
                    .pl(px(8. + depth as f32 * 20.))
                    .pr_2()
                    .text_color(if depth == 0 {
                        on_surface
                    } else {
                        on_surface_variant
                    })
                    .selected(active.clone())
                    .style_when(active, |s| {
                        s.bg(secondary_container).text_color(on_secondary_container)
                    })
                    .on_press(move || ws.jump(&anchor))
                    .child(
                        typography(heading.text.clone(), token)
                            .test_id(&format!("outline-label-{}", heading.anchor))
                            .flex_1()
                            .truncate(),
                    )
            })))
        })))
        .into_element()
}

fn toggle_edit(ws: WorkspaceStore) {
    if ws.active_tab().is_some() {
        ws.set_mode(if ws.mode() == WorkspaceMode::Reading {
            WorkspaceMode::Edit
        } else {
            WorkspaceMode::Reading
        })
    }
}
fn save_status(ws: WorkspaceStore) -> AnyElement {
    when(
        move || ws.active_tab().is_some(),
        move || {
            let dirty = move || ws.current().is_some_and(|t| t.dirty);
            row_button("保存笔记")
                .test_id("save-note")
                .px_2()
                .rounded_full()
                .text_color(on_surface_variant)
                .style_when(dirty, |s| {
                    s.bg(tertiary_container).text_color(on_tertiary_container)
                })
                .on_press(move || ws.save_active_note())
                .child(when(dirty, || {
                    view().size(px(6.)).rounded_full().bg(on_tertiary_container)
                }))
                .child(text(move || if dirty() { "未保存" } else { "已保存" }).text_sm())
        },
    )
    .into_element()
}
