use crate::{
    store::VaultStore,
    ui::{controls::*, icons::LavaIcon, theme::*},
};
use lava_core::commands::{
    CommandDescriptor, CommandId, CommandRegistry, rank_commands, rank_notes,
};
use nsh_base::{CommandApi, CommandItem};
use nsh_core::prelude::*;
use nsh_m3::theme::TypographyToken;

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Closed,
    Palette,
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    panel: Signal<Panel>,
    query: Signal<SharedString>,
    vault: VaultStore,
}

pub(crate) fn binding(vault: VaultStore, cmd: &CommandDescriptor) -> Option<String> {
    let default = cmd.default_shortcut?;
    let value = cmd
        .shortcut_key
        .map_or_else(|| default.into(), |k| vault.shortcut_for(k, default));
    (!value.is_empty()).then_some(value)
}

impl Palette {
    pub fn new(vault: VaultStore) -> Self {
        Self {
            panel: signal(Panel::Closed),
            query: signal(SharedString::default()),
            vault,
        }
    }
    pub fn open(self, commands: bool) {
        self.query.set(if commands { "> " } else { "" }.into());
        self.panel.set(Panel::Palette)
    }
    pub fn is_open(self) -> bool {
        self.panel.get() == Panel::Palette
    }
    pub fn close(self) {
        self.panel.set(Panel::Closed)
    }
    pub fn button(self) -> AnyElement {
        icon_action("命令面板", LavaIcon::More, move || self.open(true))
            .test_id("open-palette")
            .into_element()
    }
    pub fn dialogs(self, execute: impl Fn(CommandId) + Copy + 'static) -> AnyElement {
        dynamic(move || match self.panel.get() {
            Panel::Closed => None,
            Panel::Palette => Some(self.switcher(execute)),
        })
    }
    fn switcher(self, execute: impl Fn(CommandId) + Copy + 'static) -> AnyElement {
        let ws = self.vault.workspace();
        let close = move || self.close();
        let handle = component_ref::<nsh_base::Command>();
        let header = view()
            .flex_row()
            .items_center()
            .gap_1()
            .children(
                [(false, "快速切换"), (true, "命令面板")].map(|(commands, label)| {
                    let active = move || self.query.with(|q| q.starts_with('>')) == commands;
                    row_button(label)
                        .test_id(if commands {
                            "palette-mode-commands"
                        } else {
                            "palette-mode-notes"
                        })
                        .selected(active)
                        .px_3()
                        .rounded_full()
                        .style_when(active, |s| {
                            s.bg(secondary_container).text_color(on_secondary_container)
                        })
                        .on_press(move || {
                            self.open(commands);
                            if let Some(api) = handle.api::<CommandApi>() {
                                api.focus()
                            }
                        })
                        .child(typography(label, TypographyToken::LabelLarge))
                }),
            )
            .child(view().flex_1())
            .child(icon_action("关闭面板", LavaIcon::Close, close));
        let notes = computed(move || {
            let q = self.query.get();
            if q.starts_with('>') {
                return vec![];
            }
            rank_notes(
                &ws.completion_snapshot(),
                ws.active_tab().as_ref(),
                q.trim(),
            )
        });
        let items = computed(move || {
            let query = self.query.get();
            if let Some(q) = query.strip_prefix('>') {
                let empty = ws.active_tab().is_none();
                rank_commands(q.trim(), WindowClass::current().wide())
                    .into_iter()
                    .filter(|cmd| {
                        cmd.id != CommandId::MediaScanAssetsTmp
                            || os() != nsh_core::platform::Os::Android
                    })
                    .map(|cmd| {
                        let mut item = CommandItem::new(cmd.id.as_str(), cmd.label)
                            .group(cmd.group)
                            .disabled(empty && cmd.requires_editor);
                        if let Some(key) = binding(self.vault, cmd) {
                            item = item.shortcut(key)
                        }
                        item
                    })
                    .collect::<Vec<_>>()
            } else {
                notes.with(|matches| {
                    matches
                        .iter()
                        .map(|m| {
                            let path = m.path.as_str();
                            CommandItem::new(
                                format!(
                                    "{}:{path}{}",
                                    path.len(),
                                    m.anchor.as_deref().unwrap_or("")
                                ),
                                m.title.clone(),
                            )
                            .keywords([path.to_owned()])
                        })
                        .collect()
                })
            }
        });
        let command = lava_command()
            .test_id("palette-command")
            .component_ref(&handle)
            .filterable(false)
            .auto_focus(true)
            .accessibility_label("匹配结果")
            .search_accessibility_label("搜索笔记或命令")
            .placeholder("搜索笔记，输入 # 查找标题，输入 > 执行命令")
            .query(move || Some(self.query.get()))
            .on_query_change(move |q: &SharedString| self.query.set(q.clone()))
            .items(items)
            .empty(
                typography("没有匹配的结果", TypographyToken::BodyMedium)
                    .p_4()
                    .text_color(on_surface_variant),
            )
            .footer(
                typography(
                    move || format!("匹配 {} 条结果", items.with(Vec::len)),
                    TypographyToken::LabelSmall,
                )
                .px_3()
                .pt_2()
                .text_color(on_surface_variant),
            )
            .on_cancel(close)
            .on_select(move |id: &SharedString| {
                if let Some(cmd) = CommandRegistry.get(id) {
                    close();
                    execute(cmd.id)
                } else if let Some(note) = items
                    .with(|v| v.iter().position(|i| i.id == *id))
                    .and_then(|i| notes.with(|n| n.get(i).cloned()))
                {
                    close();
                    ws.open_note(note.path.clone());
                    if let Some(anchor) = note.anchor
                        && ws.active_tab() == Some(note.path)
                    {
                        ws.jump(&anchor)
                    }
                }
            });
        palette_modal(
            "palette-dialog",
            "快速切换与命令面板",
            close,
            view().gap_3().child(header).child(command),
        )
    }
}
