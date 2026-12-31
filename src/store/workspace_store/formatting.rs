use super::*;
use crate::{
    store::editor_coords::{byte, primary, range},
    ui::editor::FindBar,
};
use lava_core::{
    commands::CommandId,
    editor_ops::{TextEdit, changed_range},
    format::{self, FormatError, FormatMode, NoopEmbeddedCodeFormatter},
    frontmatter,
};
use nsh_base::editor::{Editor, EditorApi, EditorEdit};

#[derive(Clone)]
pub(super) struct AttachedEditor {
    path: VaultPath,
    handle: ComponentRef<Editor>,
    find: FindBar,
    suppress: Stored<bool>,
}

#[derive(Clone)]
pub(super) enum PendingSave {
    Save,
    Read,
    Close,
    Open(VaultPath),
    Back,
    Forward,
}

impl WorkspaceStore {
    pub(crate) fn attach_editor(
        self,
        path: VaultPath,
        handle: ComponentRef<Editor>,
        find: FindBar,
        suppress: Stored<bool>,
    ) {
        self.editor.replace(Some(AttachedEditor {
            path,
            handle,
            find,
            suppress,
        }));
        cleanup(move || {
            self.editor.try_with(|slot| {
                if slot.as_ref().is_some_and(|e| e.handle == handle) {
                    *slot = None
                }
            });
        });
    }
    fn attached(self) -> Option<AttachedEditor> {
        let path = self.active_tab()?;
        self.editor.get().filter(|e| e.path == path)
    }
    pub(crate) fn find(self, replace: bool) {
        if let Some(editor) = self.attached() {
            editor.find.show(replace)
        } else {
            self.toast("请在编辑模式下查找和替换。")
        }
    }
    pub(super) fn defer(self, action: PendingSave) -> bool {
        if !self.is_composing() {
            return false;
        }
        self.pending_explicit_save.replace(Some(action));
        true
    }
    pub(super) fn resume(self, action: PendingSave) {
        match action {
            PendingSave::Save => self.save_active_note(),
            PendingSave::Read => self.set_mode(WorkspaceMode::Reading),
            PendingSave::Close => {
                if let Some(p) = self.active_tab() {
                    self.close_tab(&p)
                }
            }
            PendingSave::Open(p) => self.open_note(p),
            PendingSave::Back => self.go_back(),
            PendingSave::Forward => self.go_forward(),
        }
    }

    pub(super) fn explicit_save(self, tab: &OpenTab) -> bool {
        let cfg = self.config.get_untracked();
        let source = &tab.buffer_source;
        let formatted = if cfg.formatting.format_on_save {
            match format::format_document(source, &cfg.formatting, &NoopEmbeddedCodeFormatter) {
                Ok(text) => text,
                Err(e) => {
                    self.toast(e.to_string());
                    return false;
                }
            }
        } else {
            None
        };
        let text = formatted.as_deref().unwrap_or(source);
        let update = frontmatter::touch_last_update_now(text, &cfg.frontmatter);
        let result = update.as_deref().unwrap_or(text);
        if self.mode() == WorkspaceMode::Reading && result != source.as_ref() {
            return self.write_and_reload(tab, result);
        }
        if result != source.as_ref() {
            // Preserve the exact draft for conflict review or a failed save.
            if !self.write_checked(tab, result) {
                return false;
            }
            let changed = self.apply_edit(tab, changed_range(source, result), false);
            self.mark_saved(&changed);
        } else if !self.save(tab) {
            return false;
        }
        self.tabs.update(|tabs| {
            if let Some(t) = tabs.iter_mut().find(|t| t.path == tab.path) {
                t.clean_source = t.buffer_source.clone();
                t.needs_format = false;
            }
        });
        true
    }

    fn apply_edit(self, tab: &OpenTab, edit: TextEdit, schedule: bool) -> OpenTab {
        let mut updated = tab.buffer_source.to_string();
        updated.replace_range(edit.range.clone(), &edit.replacement);
        if let Some(editor) = self.attached().filter(|e| e.path == tab.path)
            && let Some(api) = editor.handle.api::<EditorApi>()
        {
            let scroll = api.scroll_offset();
            editor.suppress.replace(true);
            api.edit(vec![EditorEdit::new(
                range(&tab.buffer_source, &tab.line_index, edit.range),
                edit.replacement,
            )]);
            api.set_scroll_offset(scroll);
        }
        self.replace_buffer(tab.clone(), updated, schedule)
    }

    fn command_edit(self, tab: &OpenTab, id: CommandId) -> Result<Option<TextEdit>, FormatError> {
        use CommandId::*;
        let source = &tab.buffer_source;
        let cfg = &self.config.get_untracked().formatting;
        let api = self.attached().and_then(|e| e.handle.api::<EditorApi>());
        let mode = match id {
            FormatDocument => FormatMode::Full,
            FormatDprintOnly => FormatMode::DprintOnly,
            FormatCjkSpacing => FormatMode::CjkSpacing,
            FormatCjkPunctuation => FormatMode::CjkPunctuation,
            FrontmatterTouchLastUpdate => {
                return Ok(frontmatter::force_touch_last_update_now(source)
                    .map(|s| changed_range(source, &s)));
            }
            FormatTable => {
                let at = api
                    .and_then(|api| api.selections().pop())
                    .map(|s| byte(tab, s.head));
                if let Some(at) = at
                    && format::table_range_at(source, at).is_some()
                {
                    return format::format_table_at(source, at, cfg);
                }
                self.toast("光标当前不在 Markdown 表格内。");
                return Ok(None);
            }
            _ => return Ok(None),
        };
        if let Some(selection) = api
            .as_ref()
            .and_then(|a| primary(tab, a))
            .filter(|s| !s.is_empty())
        {
            format::format_range(source, selection, mode, cfg, &NoopEmbeddedCodeFormatter)
        } else {
            Ok(
                format::format_with_mode(source, mode, cfg, &NoopEmbeddedCodeFormatter)?
                    .map(|s| changed_range(source, &s)),
            )
        }
    }

    pub(crate) fn run_format(self, id: CommandId) {
        let Some(tab) = self.current() else { return };
        if self.is_composing() {
            self.toast("请先完成输入。");
            return;
        }
        match self.command_edit(&tab, id) {
            Ok(Some(edit)) => {
                if self.mode() == WorkspaceMode::Reading {
                    let mut updated = tab.buffer_source.to_string();
                    updated.replace_range(edit.range, &edit.replacement);
                    self.write_and_reload(&tab, &updated);
                } else {
                    self.apply_edit(&tab, edit, true);
                }
            }
            Err(e) => self.toast(e.to_string()),
            Ok(None) => {}
        }
    }
}

impl WorkspaceStore {
    pub(crate) fn insert_media(self, note: &VaultPath, embed: String) {
        let Some(tab) = self.tabs().into_iter().find(|t| &t.path == note) else {
            self.toast("附件已保存，原笔记已关闭。");
            return;
        };
        let end = tab.buffer_source.len();
        let selection = self
            .attached()
            .filter(|e| e.path == tab.path)
            .and_then(|e| e.handle.api::<EditorApi>())
            .and_then(|api| primary(&tab, &api))
            .unwrap_or(end..end);
        self.apply_edit(
            &tab,
            TextEdit {
                range: selection,
                replacement: embed,
            },
            true,
        );
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn graduate_links(self, old: &VaultPath, new: &VaultPath) {
        use lava_core::media::rewrite_in_memory_note;
        for mut tab in self.tabs() {
            // The buffer, raw autosave and last explicit save can each contain
            // different links. Graduation itself is not a user edit.
            let saved = rewrite_in_memory_note(&tab.saved_source, &tab.path, old, new);
            let clean = rewrite_in_memory_note(&tab.clean_source, &tab.path, old, new);
            let buffer = rewrite_in_memory_note(&tab.buffer_source, &tab.path, old, new);
            if buffer.is_none() && saved.is_none() && clean.is_none() {
                continue;
            }
            if let Some(saved) = saved {
                tab.saved_source = saved.into();
            }
            if let Some(clean) = clean {
                tab.clean_source = clean.into();
            }
            if let Some(buffer) = buffer {
                // replace_buffer stores the whole tab, including both baselines.
                self.apply_edit(&tab, changed_range(&tab.buffer_source, &buffer), true);
            } else {
                self.tabs.update(|tabs| {
                    if let Some(t) = tabs.iter_mut().find(|t| t.path == tab.path) {
                        t.saved_source = tab.saved_source;
                        t.clean_source = tab.clean_source;
                        t.dirty = t.buffer_source != t.saved_source;
                        t.needs_format = t.buffer_source != t.clean_source;
                    }
                });
            }
        }
    }
}
impl WorkspaceStore {
    pub(crate) fn reveal_byte(self, path: &VaultPath, byte: usize) {
        if let Some(tab) = self.current()
            && &tab.path == path
            && let Some(api) = self.attached().and_then(|e| e.handle.api::<EditorApi>())
        {
            let pos = crate::store::editor_coords::position(
                tab.line_index
                    .utf8_byte_to_utf16_pos(&tab.buffer_source, byte),
            );
            api.set_selections(vec![nsh_base::editor::EditorSelection::caret(pos)]);
            api.reveal_position(pos, true)
        }
    }
}
