//! The two input snapshots stay immutable while selections update the preview.
use crate::{
    store::{ConflictTarget, VaultStore, editor_coords},
    ui::{controls::*, icons::LavaIcon, theme::*},
};
use lava_core::{
    links::VaultPath,
    syntax::SyntaxEngine,
    text_coords::Utf16LineIndex,
    vault::{self, ConflictHunk, HunkChoice, LineOrigin, checked_path},
};
use nsh_base::{
    DiffDecoration, DiffHunk, DiffIndicators, DiffInline, DiffLayout, DiffSide, DiffView,
    DiffViewApi, DiffViewStyles, text_view::PartStyle,
};
use nsh_core::{element::StyleRefinement, prelude::*};
use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

pub fn badge(vault: VaultStore) -> AnyElement {
    let count = move || vault.tree().conflicts.len() + vault.search().pending.with(Vec::len);
    when(
        move || count() > 0,
        move || {
            row_button("查看冲突")
                .test_id("conflict-badge")
                .px_3()
                .rounded_full()
                .bg(error_container)
                .text_color(on_error_container)
                .on_press(move || open(vault, None))
                .child(text(move || format!("{} 个冲突", count())).text_sm())
        },
    )
    .into_element()
}
pub fn open(vault: VaultStore, base: Option<&VaultPath>) {
    let s = vault.search();
    let target = if let Some(p) = base {
        vault
            .conflicts()
            .into_iter()
            .find(|c| c.base_path == p.as_str())
            .map(ConflictTarget::SyncthingConflict)
    } else {
        targets(vault).into_iter().next()
    };
    s.conflict.set(target)
}
fn targets(v: VaultStore) -> Vec<ConflictTarget> {
    let mut all = v.search().pending.get();
    all.extend(
        v.conflicts()
            .into_iter()
            .map(ConflictTarget::SyncthingConflict),
    );
    all
}
fn switch_conflict(v: VaultStore) -> AnyElement {
    dynamic(move || {
        let all = targets(v);
        if all.len() < 2 {
            return None;
        }
        let current = v.search().conflict.get()?;
        let at = all.iter().position(|t| *t == current)?;
        Some(
            row_button("下一个冲突")
                .px_2()
                .child(text(format!("{} / {} ›", at + 1, all.len())))
                .on_press(move || {
                    v.search()
                        .conflict
                        .set(Some(all[(at + 1) % all.len()].clone()))
                }),
        )
    })
}

struct Review {
    root: PathBuf,
    path: VaultPath,
    copy: Option<VaultPath>,
    local: String,
    remote: String,
    hunks: Vec<ConflictHunk>,
    title: String,
}
fn read(root: &Path, p: &VaultPath) -> Result<String, String> {
    let file = checked_path(root, p).map_err(|e| e.to_string())?;
    fs::read_to_string(file).map_err(|e| e.to_string())
}
impl Review {
    fn load(root: PathBuf, target: ConflictTarget) -> Result<Self, String> {
        let (path, copy, local, remote, title) = match target {
            ConflictTarget::DirtyBuffer {
                path,
                unsaved,
                disk,
            } => {
                let title = format!("{} · 磁盘版本", path.as_str());
                (path, None, unsaved, disk, title)
            }
            ConflictTarget::SyncthingConflict(info) => {
                let path =
                    VaultPath::from_vault_root(&info.base_path).map_err(|e| e.to_string())?;
                let copy =
                    VaultPath::from_vault_root(&info.conflict_path).map_err(|e| e.to_string())?;
                let local = read(&root, &path)?;
                let remote = read(&root, &copy)?;
                let title = format!(
                    "{} · {} · {} {}",
                    info.base_path, info.device_id, info.date, info.time
                );
                (path, Some(copy), local, remote, title)
            }
        };
        let hunks = vault::compute_conflict_hunks(&local, &remote);
        Ok(Self {
            root,
            path,
            copy,
            local,
            remote,
            hunks,
            title,
        })
    }
    fn remote_name(&self) -> &'static str {
        if self.copy.is_some() {
            "采纳冲突副本"
        } else {
            "采纳磁盘版本"
        }
    }
    fn finish(&self, v: VaultStore, merged: Option<String>) -> Result<(), String> {
        let s = v.search();
        let ws = v.workspace();
        let keep_both = merged.is_none();
        let Some(text) = merged.or_else(|| self.copy.is_none().then(|| self.remote.clone())) else {
            s.conflict.set(None);
            return Ok(());
        };
        if v.root().as_ref() != Some(&self.root) || ws.is_composing() {
            return Err("请结束输入后重试。".into());
        }
        let tab = ws.tabs().into_iter().find(|t| t.path == self.path);
        if (self.copy.is_none()
            && tab
                .as_ref()
                .is_none_or(|t| t.buffer_source.as_ref() != self.local))
            || (self.copy.is_some() && tab.as_ref().is_some_and(|t| t.dirty))
        {
            return Err("本地编辑已变化，请先保存或处理外部更改。".into());
        }
        let expected = if self.copy.is_some() {
            &self.local
        } else {
            &self.remote
        };
        if read(&self.root, &self.path)? != *expected
            || self
                .copy
                .as_ref()
                .is_some_and(|c| read(&self.root, c).as_ref() != Ok(&self.remote))
        {
            return Err("文件已再次更改，请取消并重新打开对比。".into());
        }
        let disk = checked_path(&self.root, &self.path).map_err(|e| e.to_string())?;
        let tracker = v.tracker();
        if keep_both {
            let stem = disk
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("笔记名称无效")?;
            let copy = disk.with_file_name(format!("{stem}-local-copy.md"));
            vault::atomic_write_new(&copy, self.local.as_bytes(), Some(&tracker))
                .map_err(|e| format!("无法另存本地副本 · {e}"))?;
        } else {
            vault::atomic_write(&disk, text.as_bytes(), Some(&tracker))
                .map_err(|e| e.to_string())?;
        }
        ws.reload_note(self.path.clone(), text);
        s.saved(self.path.clone());
        s.pending.update(|v| {
            v.retain(|t| !matches!(t,ConflictTarget::DirtyBuffer{path,..} if path==&self.path))
        });
        s.conflict.set(None);
        if let Some(copy) = &self.copy {
            let path = checked_path(&self.root, copy).map_err(|e| e.to_string())?;
            let root = self.root.clone();
            v.owner.get().run(|| {
                spawn(async move {
                    let result = crate::platform::trash_or_delete_path(path, true).await;
                    if v.root() == Some(root) {
                        if let Err(e) = result {
                            ws.toast(format!("合并已保存，无法移除冲突副本 · {e}"))
                        }
                        s.refresh(false);
                    }
                })
            });
        }
        s.refresh(false);
        Ok(())
    }
}

pub fn dialog(v: VaultStore) -> AnyElement {
    let s = v.search();
    dynamic(move || {
        let mut target = s.conflict.get()?;
        let root = untracked(|| v.root())?;
        if let ConflictTarget::DirtyBuffer { path, unsaved, .. } = &mut target
            && let Some(tab) = untracked(|| v.workspace().tabs())
                .iter()
                .find(|t| t.path == *path)
        {
            *unsaved = tab.buffer_source.to_string()
        }
        let loaded = signal_with(None, SignalEquals::Never);
        spawn(async move {
            let result = blocking(move || Review::load(root, target))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r)
                .map(Rc::new);
            loaded.try_set(Some(result));
        });
        let close = move || s.conflict.set(None);
        Some(workspace_modal(
            "conflict-dialog",
            "解决冲突",
            close,
            dynamic(move || match loaded.get() {
                Some(Ok(review)) => body(v, review),
                Some(Err(e)) => view()
                    .p_4()
                    .child(text(e).text_color(error))
                    .child(switch_conflict(v))
                    .child(row_button("取消").on_press(close).child(text("取消")))
                    .into_element(),
                None => text("正在比较版本…").p_4().into_element(),
            }),
        ))
    })
}
fn decorate(input: &str, side: DiffSide, id: &str) -> Vec<DiffDecoration> {
    let index = Utf16LineIndex::new(input);
    SyntaxEngine::shared()
        .highlight_markdown_range(input, 0, input.lines().count(), id)
        .into_iter()
        .map(|span| {
            let r = editor_coords::range(input, &index, span.range);
            DiffDecoration::new(side, r)
                .style(StyleRefinement::default().text_color(m3_color_from_rgb(span.fg)))
        })
        .collect()
}
fn diff_styles() -> DiffViewStyles {
    let mut styles = DiffViewStyles::default();
    styles.line_added = Some(PartStyle(
        StyleRefinement::default()
            .bg(diff_added_bg())
            .text_color(diff_added_fg())
            .into(),
    ));
    styles.line_deleted = Some(PartStyle(
        StyleRefinement::default()
            .bg(diff_deleted_bg())
            .text_color(diff_deleted_fg())
            .into(),
    ));
    styles
}
fn actions(
    choices: Signal<Vec<HunkChoice>>,
    index: usize,
    remote: &'static str,
    prefix: &str,
) -> AnyElement {
    view()
        .flex_row()
        .gap_1()
        .children(
            [
                (HunkChoice::KeepLocal, "保留本地"),
                (HunkChoice::AcceptRemote, remote),
            ]
            .map(|(choice, label)| {
                choice_button(label, move || {
                    choices.with(|v| v.get(index) == Some(&choice))
                })
                .test_id(&format!("{prefix}-{index}-{choice:?}"))
                .on_press(move || {
                    choices.update(|v| {
                        if let Some(c) = v.get_mut(index) {
                            *c = choice
                        }
                    })
                })
                .child(text(label).text_sm())
            }),
        )
        .into_element()
}
fn body(v: VaultStore, review: Rc<Review>) -> AnyElement {
    let data = stored(review.clone());
    let count = review.hunks.len();
    let remote = review.remote_name();
    let choices = signal(vec![HunkChoice::KeepLocal; count]);
    let result = computed(move || {
        data.with(|r| {
            Rc::new(vault::build_merged_preview(
                &r.local,
                &r.remote,
                &r.hunks,
                &choices.get(),
            ))
        })
    });
    let handle = component_ref::<DiffView>();
    let problem = signal(String::new());
    let close = move || v.search().conflict.set(None);
    let diff = nsh_base::diff_view()
        .test_id("conflict-diff")
        .component_ref(&handle)
        .highlighting(false)
        .language("markdown")
        .layout(|| {
            if WindowClass::current().wide() {
                DiffLayout::Split
            } else {
                DiffLayout::Unified
            }
        })
        .inline(DiffInline::WordAlt)
        .indicators(DiffIndicators::Classic)
        .old_value(SharedString::from(review.local.clone()))
        .new_value(SharedString::from(review.remote.clone()))
        .styles(diff_styles)
        .soft_wrap(true)
        .decorations(move || {
            let id = super::editor::theme_id(v);
            data.with(|r| {
                let mut all = decorate(&r.local, DiffSide::Old, &id);
                all.extend(decorate(&r.remote, DiffSide::New, &id));
                all
            })
        })
        .render_hunk_actions(move |h: &DiffHunk| {
            // NSH groups display lines with Histogram. Only bind an inline
            // action if both ranges agree with the immutable Myers hunk.
            let old = h.old_start as usize;
            let new = h.new_start as usize;
            data.with(|r| {
                r.hunks
                    .iter()
                    .find(|part| {
                        part.old_range == (old..old + h.old_lines as usize)
                            && part.new_range == (new..new + h.new_lines as usize)
                    })
                    .map_or_else(
                        || view().into_element(),
                        |part| actions(choices, part.index, remote, "inline"),
                    )
            })
        })
        .flex_1();
    let preview = list(
        move || result.with(|r| r.line_origins.len()),
        move |cell| {
            dynamic(move || {
                let row = result.with(|r| r.line_origins.get(cell.index()).cloned())?;
                Some(
                    view()
                        .flex_row()
                        .gap_2()
                        .px_2()
                        .when(row.origin == LineOrigin::Local, |v| {
                            v.bg(diff_deleted_bg).text_color(diff_deleted_fg)
                        })
                        .when(row.origin == LineOrigin::Remote, |v| {
                            v.bg(diff_added_bg).text_color(diff_added_fg)
                        })
                        .child(
                            text(row.line.to_string())
                                .w(px(40.))
                                .text_right()
                                .tabular_nums(),
                        )
                        .child(
                            text(row.text)
                                .test_id(&format!("merged-line-{}", row.line))
                                .flex_1()
                                .text_sm(),
                        ),
                )
            })
        },
    )
    .estimated_item_size(px(22.))
    .flex_1();
    view()
        .flex_1()
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .child(text(review.title.clone()).flex_1().truncate())
                .child(switch_conflict(v))
                .child(icon_action("上一个差异", LavaIcon::Back, move || {
                    if let Some(api) = handle.api::<DiffViewApi>() {
                        api.previous_hunk();
                    }
                }))
                .child(icon_action(
                    "下一个差异",
                    LavaIcon::Forward,
                    move || {
                        if let Some(api) = handle.api::<DiffViewApi>() {
                            api.next_hunk();
                        }
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .child(text("− 本地版本").text_color(diff_deleted_fg).flex_1())
                .child(
                    text(if review.copy.is_some() {
                        "+ 冲突副本"
                    } else {
                        "+ 磁盘版本"
                    })
                    .text_color(diff_added_fg)
                    .flex_1(),
                ),
        )
        .child(when(
            || WindowClass::current().wide(),
            move || {
                let (removed, added) = data.with(|r| {
                    r.hunks.iter().fold((0, 0), |(a, b), h| {
                        (a + h.old_range.len(), b + h.new_range.len())
                    })
                });
                view()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .child(
                        text(format!("{count} 处差异 · +{added} / −{removed}"))
                            .flex_1()
                            .text_sm(),
                    )
                    .child(
                        row_button("全部保留本地")
                            .px_2()
                            .on_press(move || choices.set(vec![HunkChoice::KeepLocal; count]))
                            .child(text("全部保留本地")),
                    )
                    .child(
                        row_button("全部采纳")
                            .px_2()
                            .on_press(move || choices.set(vec![HunkChoice::AcceptRemote; count]))
                            .child(text(format!("全部{remote}"))),
                    )
            },
        ))
        .child(diff)
        .child(
            scroll()
                .horizontal()
                .h(px(52.))
                .child(view().flex_row().gap_3().children((0..count).map(move |i| {
                    view()
                        .flex_row()
                        .gap_1()
                        .items_center()
                        .child(text(format!("#{}", i + 1)))
                        .child(actions(choices, i, remote, "hunk"))
                }))),
        )
        .child(text("合并结果预览").text_color(primary))
        .child(preview)
        .child(when(
            move || problem.with(|s| !s.is_empty()),
            move || text(move || problem.get()).text_color(error),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .justify_end()
                .items_center()
                .child(row_button("取消").on_press(close).child(text("取消")))
                .child(lava_outlined_button(
                    "保留两份文件",
                    LavaIcon::Copy,
                    move || {
                        if let Err(e) = data.get().finish(v, None) {
                            problem.set(e)
                        }
                    },
                ))
                .child(lava_filled_button(
                    "保存合并结果",
                    LavaIcon::Check,
                    move || {
                        if let Err(e) = data.get().finish(v, Some(result.get().text.clone())) {
                            problem.set(e)
                        }
                    },
                )),
        )
        .into_element()
}
