use super::split::ScrollSync;
use crate::store::editor_coords::{byte, position, primary, range};
use crate::{
    store::{FontStore, OpenTab, VaultStore, WorkspaceStore},
    ui::{editor as chrome, theme::*},
};
use lava_core::{
    completion::*,
    editor_ops::*,
    syntax::{LineHighlightSpan, SyntaxEngine, SyntaxThemeProvider},
    text_coords::Utf16LineIndex,
};
use nsh_base::editor::*;
use nsh_core::{
    element::{StyleRefinement, on_key_with_handle},
    keymap::{OverFocused, When},
    prelude::*,
};
use std::{ops::Range, time::Duration};

type Handle = ComponentRef<Editor>;

fn apply(api: &EditorApi, tab: &OpenTab, edit: Option<TextEdit>, selection: Option<Range<usize>>) {
    if let Some(e) = edit {
        api.edit(vec![EditorEdit::new(
            range(&tab.buffer_source, &tab.line_index, e.range),
            e.replacement,
        )]);
    }
    if let Some(bytes) = selection {
        let text = api.value();
        let r = range(&text, &Utf16LineIndex::new(&text), bytes);
        api.set_selections(vec![EditorSelection::new(r.start, r.end)]);
    }
}
pub(super) fn theme_id(vault: VaultStore) -> String {
    let theme = vault.vault_config().theme;
    let (id, fallback) = if dark() {
        (theme.syntax_dark, "catppuccin-frappe")
    } else {
        (theme.syntax_light, "catppuccin-latte")
    };
    if SyntaxEngine::shared().resolve(&id).is_some() {
        id
    } else {
        fallback.into()
    }
}
fn decoration(s: LineHighlightSpan, tab: &OpenTab) -> EditorDecoration {
    let mut d = EditorDecoration::default();
    d.range = range(&tab.buffer_source, &tab.line_index, s.range);
    let mut style = StyleRefinement::default().text_color(m3_color_from_rgb(s.fg));
    if s.bold {
        d.font_weight = Some(FontWeight::BOLD)
    }
    if s.italic {
        style = style.italic()
    }
    if s.underline {
        style = style.underline()
    }
    d.style = Some(style.into());
    d
}

fn highlight(vault: VaultStore, viewport: Signal<(usize, usize)>) -> Signal<Vec<EditorDecoration>> {
    let ws = vault.workspace();
    let decorations = signal(vec![]);
    let generation = stored(0u64);
    let source = computed(move || ws.current().map(|t| t.buffer_source));
    let id = computed(move || theme_id(vault));
    effect(move || {
        let job = generation.with(|n| {
            *n += 1;
            *n
        });
        if ws.is_composing() {
            return;
        }
        let Some(text) = source.get() else { return };
        let theme = id.get();
        let (start, end) = viewport.get();
        spawn(async move {
            timer(Duration::from_millis(32)).await;
            if generation.try_with(|n| *n) != Some(job) {
                return;
            }
            let input = text.to_string();
            let result = blocking(move || {
                SyntaxEngine::shared().highlight_markdown_range(
                    &input,
                    start.saturating_sub(80),
                    end + 80,
                    &theme,
                )
            })
            .await;
            if let Ok(spans) = result
                && generation.try_with(|n| *n) == Some(job)
                && let Some(tab) = ws.current()
                && tab.buffer_source == text
            {
                decorations.try_set(spans.into_iter().map(|s| decoration(s, &tab)).collect());
            }
        });
    });
    decorations
}

fn completion_items(
    vault: VaultStore,
    registry: &CompletionRegistry,
    req: &EditorCompletionRequest,
) -> Vec<EditorCompletionItem> {
    let ws = vault.workspace();
    let Some(tab) = ws.current() else {
        return vec![];
    };
    let text = &tab.buffer_source;
    let offset = |o: u32| tab.line_index.utf16_offset_to_utf8_byte(text, o as usize);
    let cursor = offset(req.offset);
    let query_start = offset(req.query_start);
    if query_start > cursor || text[query_start..cursor] != req.query {
        return vec![];
    }
    let ctx = CompletionContext {
        doc_text: text,
        cursor_byte: cursor,
        trigger: match req.trigger {
            EditorCompletionTrigger::Invoked => CompletionTrigger::Invoked,
            EditorCompletionTrigger::Character => CompletionTrigger::TriggerCharacter,
            EditorCompletionTrigger::Typing => CompletionTrigger::Incomplete,
        },
        trigger_char: req.character.as_deref(),
        current_note: &tab.path,
        snapshot: &ws.completion_snapshot(),
        enabled: &vault.vault_config().editor.enhancements,
    };
    registry
        .provide(&ctx)
        .into_iter()
        .enumerate()
        .map(|(rank, c)| {
            // NSH refines the list after a trigger using only the text after
            // that trigger. Rank file names within the directory already typed.
            let prefix = text
                .get(c.replace_utf8.start..query_start)
                .unwrap_or_default();
            let filter = c.filter_text.or_else(|| {
                c.label
                    .strip_prefix(prefix)
                    .filter(|_| !prefix.is_empty())
                    .map(str::to_owned)
            });
            let mut item = EditorCompletionItem::new(c.label);
            item.kind = Some(match c.kind {
                CompletionKind::Snippet => EditorCompletionKind::Snippet,
                CompletionKind::Keyword => EditorCompletionKind::Keyword,
                CompletionKind::File => EditorCompletionKind::File,
                CompletionKind::Folder => EditorCompletionKind::Folder,
                CompletionKind::Value => EditorCompletionKind::Value,
                CompletionKind::Text => EditorCompletionKind::Text,
            });
            item.range = Some(range(text, &tab.line_index, c.replace_utf8));
            item.insert_text = Some(c.insert_text.into());
            item.detail = c.detail.map(Into::into);
            item.documentation = c.documentation.map(Into::into);
            item.filter_text = filter.map(Into::into);
            item.sort_text = Some(c.sort_text.unwrap_or_else(|| format!("{rank:08}")).into());
            item
        })
        .collect()
}

fn table_keys(vault: VaultStore, handle: Handle, focused: Signal<bool>, popup: Signal<bool>) {
    let ws = vault.workspace();
    effect(move || {
        if !focused.get()
            || ws.is_composing()
            || popup.get()
            || !vault.vault_config().editor.enhancements.table_navigation
        {
            return;
        }
        for key in ["tab", "shift+tab", "enter"] {
            let options = KeyOptions {
                when: When::Always,
                over_focused: OverFocused::Always,
                ..Default::default()
            };
            let binding = stored(None::<nsh_core::element::KeyBindingHandle>);
            let key_handle = on_key_with_handle(key, options, move |_| {
                let Some(api) = handle.api::<EditorApi>() else {
                    return;
                };
                let action = ws.current().and_then(|tab| {
                    let selection = api.selections();
                    let [s] = selection.as_slice() else {
                        return None;
                    };
                    if s.head.line != s.anchor.line {
                        return None;
                    }
                    let at = byte(&tab, s.head);
                    let action = if key == "enter" {
                        table_enter_edit(&tab.buffer_source, at)
                    } else {
                        table_tab_edit(&tab.buffer_source, at, key == "shift+tab")
                    }?;
                    Some((tab, action))
                });
                if let Some((tab, action)) = action {
                    apply(&api, &tab, action.edit, Some(action.selection))
                } else {
                    // Pass the key down to the editor, including native snippet tab stops.
                    binding.with(|h| {
                        if let Some(h) = h {
                            h.pass_on()
                        }
                    });
                }
            });
            binding.replace(Some(key_handle));
        }
    });
}

fn paste(vault: VaultStore, handle: Handle, event: &PasteEvent) {
    if !event.files.is_empty()
        || !event.uris.is_empty()
        || event.text.is_empty()
        || !event.too_large.is_empty()
    {
        vault.media().paste(event);
        return;
    }
    let Some(api) = handle.api::<EditorApi>() else {
        return;
    };
    let Some(tab) = vault.workspace().current() else {
        return;
    };
    if vault.vault_config().editor.enhancements.url_paste_link
        && let Some(selection) = primary(&tab, &api)
        && let Some(edit) = url_paste_edit(&tab.buffer_source, selection, &event.text)
    {
        let at = edit.range.start + edit.replacement.len();
        apply(&api, &tab, Some(edit), Some(at..at));
    } else {
        api.insert(event.text.clone())
    }
}

fn definition(ws: WorkspaceStore, handle: Handle, e: &EditorDefinitionRequest) {
    let Some(api) = handle.api::<EditorApi>() else {
        return;
    };
    let Some(tab) = ws.current() else { return };
    let at = tab
        .line_index
        .utf16_offset_to_utf8_byte(&tab.buffer_source, e.offset as usize);
    let Some(link) = definition_link_at(&tab.path, &tab.buffer_source, at) else {
        api.hide_definition_link();
        return;
    };
    if e.trigger == EditorDefinitionTrigger::Hover {
        api.present_definition_link(
            e.id,
            range(
                &tab.buffer_source,
                &tab.line_index,
                link.underline_utf8_range,
            ),
        )
    } else {
        ws.open_target(link.target)
    }
}

fn sync_buffer(ws: WorkspaceStore, handle: Handle, initial: &OpenTab) -> Stored<std::rc::Rc<str>> {
    let path = initial.path.clone();
    let synced = stored(initial.buffer_source.clone());
    effect(move || {
        let Some(tab) = ws.current() else { return };
        if tab.path != path
            || ws.is_composing()
            || synced.with(|old| std::rc::Rc::ptr_eq(old, &tab.buffer_source))
        {
            return;
        }
        synced.replace(tab.buffer_source.clone());
        untracked(|| {
            if let Some(api) = handle.api::<EditorApi>() {
                let old = api.value();
                if old != tab.buffer_source.as_ref() {
                    let edit = changed_range(&old, &tab.buffer_source);
                    api.edit(vec![EditorEdit::new(
                        range(&old, &Utf16LineIndex::new(&old), edit.range),
                        edit.replacement,
                    )]);
                }
            }
        });
    });
    effect(move || {
        let Some(anchor) = ws.anchor() else { return };
        if let Some(tab) = untracked(|| ws.current())
            && let Some(h) = tab.preview_doc.headings.iter().find(|h| h.anchor == anchor)
        {
            let pos = position(
                tab.line_index
                    .utf8_byte_to_utf16_pos(&tab.buffer_source, h.byte_offset),
            );
            request_animation_frame(move |_| {
                if let Some(api) = handle.api::<EditorApi>() {
                    api.set_selections(vec![EditorSelection::caret(pos)]);
                    api.reveal_position(pos, true)
                }
            });
        }
    });
    synced
}

pub(crate) fn source_pane(vault: VaultStore, sync: Option<ScrollSync>) -> AnyElement {
    let ws = vault.workspace();
    let fonts = use_context::<FontStore>();
    dynamic(move || {
        let path = ws.active_tab()?;
        let tab = untracked(|| ws.current())?;
        let handle = sync.map_or_else(component_ref::<Editor>, |s| s.editor);
        let focused = signal(false);
        let popup = signal(false);
        let viewport = signal((0, 48));
        let find = chrome::FindBar::new(handle);
        let registry = CompletionRegistry::default();
        let triggers = registry
            .trigger_chars()
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>();
        let decorations = highlight(vault, viewport);
        table_keys(vault, handle, focused, popup);
        let prev_text = sync_buffer(ws, handle, &tab);
        let suppress_auto_space_once = stored(false);
        ws.attach_editor(path.clone(), handle, find, suppress_auto_space_once);
        let marked = signal(false);
        effect(move || {
            let composing = marked.get();
            spawn(async move { ws.set_composing(composing) });
        });
        cleanup(move || {
            if ws.is_composing() {
                ws.set_composing(false)
            }
        });
        let editor = nsh_base::editor()
            .key(path.as_str().to_owned())
            .test_id("editor")
            .component_ref(&handle)
            .accessibility_label("Markdown 源码")
            .default_value(SharedString::from(tab.buffer_source.to_string()))
            .language("markdown")
            .highlighting(false)
            .auto_focus(true)
            .line_numbers(move || vault.vault_config().editor.line_numbers)
            .soft_wrap(move || vault.vault_config().editor.soft_wrap)
            .folding(true)
            .auto_indent(true)
            .auto_close(true)
            .active_line(true)
            .font_family(move || {
                fonts.map(|fonts| fonts.family(vault.vault_config().typography.editor_font_family))
            })
            .font_size(move || px(vault.vault_config().typography.editor_font_size as f32))
            .line_height(move || {
                let cfg = vault.vault_config().typography;
                px((cfg.editor_font_size as f32 * cfg.line_height).round())
            })
            .styles(move || chrome::styles(&theme_id(vault), marked, popup))
            .decorations(decorations)
            .completion(true)
            .completion_trigger_characters(triggers)
            .on_completion_request(move |req: &EditorCompletionRequest| {
                if let Some(api) = handle.api::<EditorApi>() {
                    let items = completion_items(vault, &registry, req);
                    api.present_completions(req.id, items, Some(false));
                }
            })
            .on_completion_accept(move |_: &EditorCompletionAcceptEvent| popup.set(false))
            .on_definition_request(move |req: &EditorDefinitionRequest| definition(ws, handle, req))
            .paste_behavior(PasteBehavior::Report)
            .on_paste(move |e: &PasteEvent| paste(vault, handle, e))
            .on_focus(move || focused.set(true))
            .on_blur(move || {
                focused.set(false);
                popup.set(false);
            })
            .on_composition_change(move |e: &Composition| ws.set_composing(e.composing))
            .on_change(move |s: &SharedString| {
                if ws.active_tab().as_ref() == Some(&path) {
                    let suppressed = suppress_auto_space_once.with(std::mem::take);
                    let prev = prev_text.get();
                    let curr = ws.update_buffer(s.to_string());
                    prev_text.replace(curr.clone());
                    if !suppressed
                        && !ws.is_composing()
                        && vault
                            .vault_config()
                            .editor
                            .enhancements
                            .cjk_auto_space_on_edit
                        && let Some(api) = handle.api::<EditorApi>()
                        && let [selection] = api.selections().as_slice()
                        && selection.head == selection.anchor
                        && let Some(current) = ws.current()
                        && let cursor = byte(&current, selection.head)
                        && let Some(edit) =
                            lava_core::format::live_cjk_space_edit(&prev, &curr, cursor)
                    {
                        suppress_auto_space_once.replace(true);
                        let caret = cursor + usize::from(edit.range.start < cursor);
                        apply(&api, &current, Some(edit), Some(caret..caret));
                    }
                }
            })
            .search(move || find.search())
            .on_search_change(move |s: &EditorSearchResult| find.result.set(s.clone()))
            .on_scroll(move |e: &EditorEvent| {
                if let EditorEvent::Scroll(offset, content, size) = e {
                    if let Some(api) = handle.api::<EditorApi>() {
                        let visible = api.visible_range();
                        if let Some(tab) = ws.current() {
                            let line = |pos| tab.line_index.line_of_byte(byte(&tab, pos));
                            viewport.set((line(visible.start), line(visible.end)));
                        }
                    }
                    if let Some(sync) = sync {
                        sync.editor_scroll(offset.y.0, content.height.0 - size.height.0)
                    }
                }
            })
            .flex_1();
        Some(
            view()
                .flex_1()
                .pb_keyboard()
                .test_id("editor-drop")
                .on_file_drop(move |e: &FileDropEvent| {
                    if e.files.is_empty() {
                        vault.media().insert_paths(&e.uris)
                    } else {
                        vault.media().insert_picked(&e.files)
                    }
                })
                .child(fonts.map(chrome::banner))
                .child(view().flex_1().child(editor).child(find.view()))
                .child(when(
                    || WindowClass::current() == WindowClass::Compact,
                    move || {
                        chrome::toolbar(move |action| {
                            let Some(api) = handle.api::<EditorApi>() else {
                                return;
                            };
                            api.focus();
                            match action {
                                chrome::Action::Media => vault.media().pick(),
                                chrome::Action::Run(cmd) => api.run(cmd),
                                chrome::Action::Wrap(before, after) => {
                                    if let Some(tab) = ws.current()
                                        && let Some(sel) = primary(&tab, &api)
                                    {
                                        let (edit, selection) =
                                            wrap_selection(&tab.buffer_source, sel, before, after);
                                        apply(&api, &tab, Some(edit), Some(selection))
                                    }
                                }
                            }
                        })
                    },
                )),
        )
    })
}
