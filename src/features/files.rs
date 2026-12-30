use super::search::{Navigation, Panel};
use crate::{
    platform,
    store::VaultStore,
    ui::{
        controls::*,
        icons::{LavaIcon, lava_icon},
        theme::*,
    },
};
use lava_core::{
    links::VaultPath,
    vault::{VaultNode, VaultNodeKind},
};
use nsh_core::prelude::*;
use nsh_m3::theme::TypographyToken;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Note,
    Folder,
    Rename,
    Move,
    Delete,
}

#[derive(Clone, Copy)]
pub struct Files {
    vault: VaultStore,
    nav: Navigation,
    prompt: Signal<Option<(Action, VaultPath)>>,
}
#[derive(Clone, PartialEq)]
struct Row {
    path: VaultPath,
    depth: usize,
    folder: bool,
    expanded: bool,
    conflict: bool,
    count: Option<usize>,
}

fn flatten(nodes: &[VaultNode], depth: usize, expanded: &HashSet<VaultPath>, out: &mut Vec<Row>) {
    for n in nodes {
        let folder = n.kind == VaultNodeKind::Directory;
        let is_expanded = folder && expanded.contains(&n.path);
        out.push(Row {
            path: n.path.clone(),
            depth,
            folder,
            expanded: is_expanded,
            conflict: n.has_conflict,
            count: n.asset_count,
        });
        if is_expanded {
            flatten(&n.children, depth + 1, expanded, out);
        }
    }
}
impl Files {
    pub fn new(vault: VaultStore, nav: Navigation) -> Self {
        Self {
            vault,
            nav,
            prompt: signal(None),
        }
    }
    pub fn open_drawer(self) {
        self.nav.drawer.set(true)
    }
    pub fn new_note(self) {
        self.ask(Action::Note, VaultPath::root());
    }
    fn ask(self, action: Action, path: VaultPath) {
        self.vault.workspace().dismiss();
        if action == Action::Delete && !self.vault.vault_config().vault.confirm_before_delete {
            self.vault.delete_path(path);
        } else {
            self.prompt.set(Some((action, path)));
        }
    }
    fn activate(self, row: &Row) {
        if row.folder {
            self.vault.workspace().toggle_folder(&row.path);
        } else {
            self.vault.workspace().open_note(row.path.clone());
            self.nav.drawer.set(false);
        }
    }
    fn row(self, row: Row) -> AnyElement {
        let name = row.path.file_name().unwrap_or_default().to_string();
        let ws = self.vault.workspace();
        let path = row.path.clone();
        let active = move || ws.active_tab().as_ref() == Some(&path);
        let menu = signal(false);
        let action = |a: Action, label: &'static str, icon: LavaIcon| {
            let path = row.path.clone();
            nsh_m3::menu_item()
                .min_h(px(48.))
                .label(label)
                .leading_icon(lava_icon(icon, 18.))
                .on_select(move || self.ask(a, path.clone()))
        };
        let target = row.clone();
        let reveal = row.path.clone();
        let path = row.path.as_str();
        let (icon, size) = if row.folder {
            (LavaIcon::Folder, 18.)
        } else {
            (LavaIcon::FileText, 16.)
        };
        let button = row_button(name.clone())
            .test_id(&format!("file-{path}"))
            .gap_0()
            .flex_1()
            .selected(active.clone())
            .expanded(row.folder.then_some(row.expanded))
            .style_when(active, |s| {
                s.bg(secondary_container).text_color(on_secondary_container)
            })
            .style_when(menu, |s| s.bg(surface_container_high))
            .pl(px(8. + row.depth.min(6) as f32 * 20.))
            .pr_2()
            .on_press(move || self.activate(&target))
            .when(row.folder, |b| {
                let chevron = if row.expanded {
                    LavaIcon::Down
                } else {
                    LavaIcon::Next
                };
                b.child(
                    view()
                        .test_id(&format!("tree-chevron-{path}"))
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .w(px(20.))
                        .child(lava_icon(chevron, 16.)),
                )
            })
            .child(
                view()
                    .test_id(&format!("tree-icon-{path}"))
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .w(px(18.))
                    .mr_2()
                    .child(lava_icon(icon, size)),
            )
            .child(
                text(name)
                    .test_id(&format!("tree-label-{path}"))
                    .text_sm()
                    .flex_1()
                    .truncate(),
            )
            .when_some(row.count, |b, n| {
                b.child(text(n.to_string()).text_sm().tabular_nums().ml_2().mr_1())
            });
        let more = icon_action(
            format!("更多操作 · {}", row.path.as_str()),
            LavaIcon::More,
            move || menu.set(true),
        );
        nsh_m3::context_menu()
            .open(move || Some(menu.get()))
            .on_open_change(move |event: &nsh_m3::MenuEvent| {
                if let nsh_m3::MenuEvent::OpenChange(open, _) = event {
                    menu.set(*open)
                }
            })
            .trigger(
                view()
                    .flex_row()
                    .items_center()
                    .child(button)
                    .when(row.conflict, |v| {
                        let path = row.path.clone();
                        v.child(
                            icon_action("查看文件冲突", LavaIcon::Warning, move || {
                                self.nav.drawer.set(false);
                                super::conflict::open(self.vault, Some(&path));
                            })
                            .text_color(error),
                        )
                    })
                    .child(more),
            )
            .when(row.folder, |m| {
                m.child(action(Action::Note, "新建笔记", LavaIcon::Plus))
                    .child(action(Action::Folder, "新建文件夹", LavaIcon::NewFolder))
            })
            .child(action(Action::Rename, "重命名", LavaIcon::Edit))
            .child(action(Action::Move, "移动", LavaIcon::Move))
            .child(
                nsh_m3::menu_item()
                    .min_h(px(48.))
                    .label("在文件管理器中显示")
                    .leading_icon(lava_icon(LavaIcon::Open, 18.))
                    .on_select(move || {
                        if let Some(root) = self.vault.root() {
                            platform::reveal_in_file_manager(reveal.to_fs_path(&root));
                        }
                    }),
            )
            .child(action(Action::Delete, "删除", LavaIcon::Delete))
            .into_element()
    }

    pub fn tree(self) -> AnyElement {
        let vault = self.vault;
        let rows = computed(move || {
            let mut out = vec![];
            let expanded = self.vault.workspace().expanded_folders();
            flatten(&vault.tree().nodes, 0, &expanded, &mut out);
            out
        });
        let list = list(
            move || rows.with(Vec::len),
            move |at| {
                let current = computed(move || rows.with(|v| v.get(at.index()).cloned()));
                dynamic(move || current.get().map(|row| self.row(row)))
            },
        )
        .keys(move || rows.with(|v| v.iter().map(|row| row.path.clone()).collect::<Vec<_>>()))
        .estimated_item_size(target_size)
        .flex_1();
        view()
            .test_id("file-tree")
            .flex_1()
            .bg(surface_container_low)
            .text_color(on_surface)
            .px_2()
            .py_2()
            .gap_2()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .pl_2()
                    .child(
                        typography(
                            move || vault.tree().root_name.clone(),
                            TypographyToken::TitleMedium,
                        )
                        .truncate()
                        .flex_1(),
                    )
                    .child(icon_action("新建笔记", LavaIcon::Plus, move || {
                        self.new_note()
                    }))
                    .child(icon_action(
                        "新建文件夹",
                        LavaIcon::NewFolder,
                        move || self.ask(Action::Folder, VaultPath::root()),
                    ))
                    .child(icon_action("切换排序", LavaIcon::Sort, move || {
                        vault.toggle_sort()
                    })),
            )
            .child(list)
            .child(when(
                || !WindowClass::current().wide(),
                move || {
                    view().children(
                        [
                            ("全文搜索", Some(Panel::Search)),
                            ("反向链接", Some(Panel::Backlinks)),
                            ("设置", None),
                        ]
                        .map(|(label, target)| {
                            row_button(label)
                                .px_3()
                                .on_press(move || {
                                    if let Some(panel) = target {
                                        self.nav.open(panel)
                                    } else {
                                        super::settings::open(self.nav)
                                    }
                                })
                                .child(
                                    text(move || {
                                        if target == Some(Panel::Backlinks) {
                                            format!(
                                                "反向链接 ({})",
                                                vault.search().backlinks.with(Vec::len)
                                            )
                                        } else {
                                            label.to_owned()
                                        }
                                    })
                                    .flex_1(),
                                )
                                .child(lava_icon(LavaIcon::Next, 18.))
                        }),
                    )
                },
            ))
            .child(when(vault.search().indexing, || {
                text("正在索引笔记…")
                    .test_id("indexing-indicator")
                    .px_2()
                    .text_sm()
                    .text_color(on_surface_variant)
            }))
            .child(super::media::assets_tmp_badge(vault.media(), vault))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .px_2()
                    .child(
                        text(move || format!("{} 篇笔记", vault.note_count()))
                            .text_sm()
                            .text_color(on_surface_variant)
                            .flex_1(),
                    )
                    .child(icon_action("刷新目录", LavaIcon::Reset, move || {
                        vault.search().refresh(true)
                    })),
            )
            .into_element()
    }

    pub fn sheet(self) -> AnyElement {
        nsh_base::sheet()
            .side(Placement::Left)
            .open(move || Some(self.nav.drawer.get()))
            .grabber(false)
            .accessibility_label("文件目录")
            .on_open_change(move |ev: &nsh_base::SheetEvent| {
                if let nsh_base::SheetEvent::OpenChange(value, _) = ev {
                    self.nav.drawer.set(*value)
                }
            })
            .popup_style(|s| {
                s.bg(surface_container_low)
                    .w(px(320.))
                    .max_w_full()
                    .h_full()
            })
            .backdrop_style(|s| s.bg(|| scrim().opacity(0.35)))
            .child(view().p_safe_area().flex_1().child(self.tree()))
            .into_element()
    }

    fn submit(self, action: Action, path: &VaultPath, input: &str) -> bool {
        let value = input.trim();
        let vault = self.vault;
        match action {
            Action::Note => vault.create_note(path, value),
            Action::Folder => vault.create_folder(path, value),
            Action::Rename | Action::Move => {
                let mut raw = if action == Action::Move {
                    value.to_owned()
                } else {
                    if value.contains(['/', '\\']) {
                        vault.workspace().toast("请使用移动操作更改目录。");
                        return false;
                    }
                    format!(
                        "{}/{value}",
                        path.parent().unwrap_or_else(VaultPath::root).as_str()
                    )
                };
                if value.is_empty() || value.ends_with(['/', '\\']) || matches!(value, "." | "..") {
                    vault.workspace().toast("请输入有效名称。");
                    return false;
                }
                if path.is_note() && !raw.to_ascii_lowercase().ends_with(".md") {
                    raw.push_str(".md");
                }
                let Ok(new) = VaultPath::from_vault_root(&raw) else {
                    vault.workspace().toast("请输入有效的库内路径。");
                    return false;
                };
                vault.rename_path(path, &new)
            }
            Action::Delete => {
                vault.delete_path(path.clone());
                true
            }
        }
    }
    pub fn dialogs(self) -> AnyElement {
        dynamic(move || {
            let (action, path) = self.prompt.get()?;
            let (title, initial) = match action {
                Action::Note => ("新建笔记", ""),
                Action::Folder => ("新建文件夹", ""),
                Action::Rename => ("重命名", path.file_name().unwrap_or_default()),
                Action::Move => ("移动", path.as_str()),
                Action::Delete => ("删除", ""),
            };
            let value = signal(SharedString::from(initial.to_owned()));
            let delete = action == Action::Delete;
            let cancel = move || {
                self.prompt.set(None);
                self.vault.workspace().dismiss();
            };
            let submit = move || {
                if self.submit(action, &path, &value.get()) {
                    self.prompt.set(None);
                    if action == Action::Note {
                        self.nav.drawer.set(false);
                    }
                }
            };
            let enter = submit.clone();
            let hint = if delete {
                "将删除该项目及其全部内容。如果回收站不可用，文件将永久删除。"
            } else if action == Action::Move {
                "输入完整的库内目标路径，包含文件名。"
            } else {
                "名称"
            };
            let body = view()
                .p_6()
                .gap_4()
                .rounded_2xl()
                .bg(surface_container_high)
                .text_color(on_surface)
                .w_full()
                .max_w(px(440.))
                .child(typography(title, TypographyToken::TitleLarge))
                .child(
                    text(self.prompt.get()?.1.as_str().to_string())
                        .text_sm()
                        .text_color(on_surface_variant),
                )
                .child(text(hint).text_sm())
                .when(!delete, |v| {
                    v.child(
                        nsh_base::input()
                            .test_id("file-input")
                            .label("名称")
                            .value(move || value.get().to_string())
                            .auto_focus(true)
                            .on_change(move |s: &str| value.set(s.to_owned().into()))
                            .on_submit(move |_: &str| enter())
                            .min_h(px(48.))
                            .px_3()
                            .border_1()
                            .rounded_lg()
                            .border_color(outline)
                            .focus(|s| s.border_color(primary)),
                    )
                })
                .child(when(
                    move || self.vault.toast_message().is_some(),
                    move || {
                        text(move || self.vault.toast_message().unwrap_or_default())
                            .text_color(error)
                    },
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(
                            row_button("取消")
                                .px_3()
                                .on_press(cancel)
                                .child(text("取消")),
                        )
                        .child(lava_filled_button(
                            if delete { "确认删除" } else { "确定" },
                            if delete {
                                LavaIcon::Delete
                            } else {
                                LavaIcon::Check
                            },
                            submit,
                        )),
                );
            Some(
                nsh_base::dialog().label(title).on_cancel(cancel).child(
                    view()
                        .flex_1()
                        .p_4()
                        .pb_keyboard()
                        .bg(|| scrim().opacity(0.32))
                        .justify_center()
                        .items_center()
                        .child(body),
                ),
            )
        })
    }
}
