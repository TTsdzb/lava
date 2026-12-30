use crate::{
    store::{MediaStatus, MediaStore, VaultStore},
    ui::{
        controls::*,
        icons::{LavaIcon, lava_icon},
        theme::*,
    },
};
use nsh_core::{AccessibilityState, Checked, prelude::*};
use nsh_m3::theme::TypographyToken;

pub fn ffmpeg_banner(media: MediaStore) -> AnyElement {
    when(
        move || media.missing_ffmpeg(),
        move || {
            view()
                .test_id("ffmpeg-banner")
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .bg(tertiary_container)
                .text_color(on_tertiary_container)
                .child(lava_icon(LavaIcon::Warning, 18.))
                .child(
                    text("未检测到 ffmpeg，音视频将暂留队列或原样保存")
                        .flex_1()
                        .text_sm(),
                )
                .child(
                    row_button("选择路径…")
                        .px_2()
                        .on_press(move || {
                            #[cfg(not(target_os = "android"))]
                            media.select_ffmpeg()
                        })
                        .child(text("选择路径…")),
                )
                .child(icon_action(
                    "关闭 ffmpeg 提示",
                    LavaIcon::Close,
                    move || media.state.missing_ffmpeg.set(false),
                ))
        },
    )
    .into_element()
}

pub fn assets_tmp_badge(media: MediaStore, vault: VaultStore) -> AnyElement {
    let state = media.state;
    when(
        move || vault.pending_assets_tmp_count() > 0,
        move || {
            view()
                .gap_2()
                .child(when(state.queue_open, move || queue_panel(media)))
                .child(
                    row_button("临时媒体队列")
                        .test_id("assets-tmp-badge")
                        .bg(tertiary_container)
                        .text_color(on_tertiary_container)
                        .px_2()
                        .selected(state.queue_open)
                        .on_press(move || state.queue_open.update(|open| *open = !*open))
                        .child(
                            text(move || {
                                format!(
                                    "assets-tmp · {} 项待压缩",
                                    vault.pending_assets_tmp_count()
                                )
                            })
                            .flex_1()
                            .text_sm(),
                        )
                        .child(lava_icon(LavaIcon::Down, 18.)),
                )
        },
    )
    .into_element()
}
fn queue_panel(media: MediaStore) -> AnyElement {
    let state = media.state;
    let queue = computed(move || media.pending_items());
    let desktop = os() != nsh_core::platform::Os::Android;
    let rows = list(
        move || queue.with(Vec::len),
        move |at| {
            let item = computed(move || queue.with(|items| items.get(at.index()).cloned()));
            dynamic(move || {
                let item = item.get()?;
                let retry = matches!(
                    item.status,
                    MediaStatus::Failed(_) | MediaStatus::WaitingFfmpeg
                );
                let status = match item.status {
                    MediaStatus::Pending if desktop => "等待扫描".into(),
                    MediaStatus::Pending => "等待桌面端处理".into(),
                    MediaStatus::Queued => "排队中".into(),
                    MediaStatus::Running(p) if p > 0. => format!("处理中 · {:.0}%", p * 100.),
                    MediaStatus::Running(_) => "处理中…".into(),
                    MediaStatus::Done(_) => "处理完成".into(),
                    MediaStatus::WaitingFfmpeg => "等待 ffmpeg".into(),
                    MediaStatus::Failed(e) => format!("处理失败 · {e}"),
                };
                Some(
                    view()
                        .flex_row()
                        .gap_1()
                        .items_center()
                        .py_1()
                        .child(
                            view()
                                .flex_1()
                                .gap_1()
                                .child(text(item.file_name.clone()).truncate().text_sm())
                                .child(text(status).text_xs().truncate().text_color(move || {
                                    if retry { error() } else { on_surface_variant() }
                                })),
                        )
                        .when(retry, |v| {
                            v.child(
                                row_button("重试")
                                    .px_1()
                                    .text_color(primary)
                                    .disabled(state.orphan_scanning)
                                    .on_press(move || {
                                        #[cfg(not(target_os = "android"))]
                                        media.retry(&item.file_name)
                                    })
                                    .child(text("重试").text_sm()),
                            )
                        }),
                )
            })
        },
    )
    .keys(move || {
        queue.with(|items| {
            items
                .iter()
                .map(|i| i.vault_path.clone())
                .collect::<Vec<_>>()
        })
    })
    .estimated_item_size(px(56.))
    .h(move || px(queue.with(Vec::len).min(4) as f32 * 56.));
    view()
        .test_id("assets-tmp-queue")
        .bg(surface_container_high)
        .rounded_xl()
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .child(typography("临时媒体队列", TypographyToken::TitleSmall).flex_1())
                .child(icon_action("关闭队列", LavaIcon::Close, move || {
                    state.queue_open.set(false)
                })),
        )
        .child(rows)
        .child(when(
            move || queue.with(Vec::is_empty),
            move || {
                text(if desktop {
                    "等待文件写入完成或手动扫描。"
                } else {
                    "在桌面端打开知识库后处理。"
                })
                .text_sm()
                .text_color(on_surface_variant)
            },
        ))
        .when(desktop, |v| {
            v.child(
                row_button("立即扫描")
                    .justify_center()
                    .text_color(primary)
                    .disabled(move || state.busy.get() || state.orphan_scanning.get())
                    .on_press(move || {
                        #[cfg(not(target_os = "android"))]
                        media.scan_assets_tmp()
                    })
                    .child(text("立即扫描")),
            )
        })
        .into_element()
}

fn modal(
    label: &'static str,
    cancel: impl Fn() + 'static,
    content: impl IntoElement,
) -> AnyElement {
    nsh_base::dialog()
        .label(label)
        .on_cancel(cancel)
        .child(
            view()
                .flex_1()
                .p_safe_area()
                .p_4()
                .justify_center()
                .items_center()
                .bg(|| scrim().opacity(0.32))
                .child(
                    view()
                        .w_full()
                        .max_w(px(540.))
                        .rounded_2xl()
                        .bg(surface_container_high)
                        .text_color(on_surface)
                        .p_4()
                        .gap_3()
                        .child(content),
                ),
        )
        .into_element()
}
pub fn picker(media: MediaStore) -> AnyElement {
    let open = media.state.picker_open;
    when(open, move || {
        let close = move || open.set(false);
        modal(
            "插入媒体文件",
            close,
            view()
                .gap_2()
                .child(typography("插入媒体文件", TypographyToken::TitleLarge))
                .child(lava_tonal_button(
                    "从相册选择",
                    LavaIcon::Image,
                    move || media.mobile_pick(true),
                ))
                .child(lava_outlined_button(
                    "从文件选择",
                    LavaIcon::Folder,
                    move || media.mobile_pick(false),
                ))
                .child(
                    row_button("取消")
                        .justify_center()
                        .on_press(close)
                        .child(text("取消")),
                ),
        )
    })
    .into_element()
}

fn orphan_list(media: MediaStore, confirm: Signal<bool>) -> AnyElement {
    let items = media.state.orphans;
    list(
        move || items.with(Vec::len),
        move |at| {
            let index = at.index();
            let asset =
                computed(move || items.with(|rows| rows.get(index).map(|r| r.asset.clone())));
            let selected = move || items.with(|rows| rows.get(index).is_some_and(|r| r.selected));
            dynamic(move || {
                let asset = asset.get()?;
                let name = asset.path.as_str().to_owned();
                let size = file_size(asset.size_bytes);
                let modified = asset
                    .modified
                    .map(|m| format!(" · {}", lava_core::media::modified_label(m)))
                    .unwrap_or_default();
                let thumb = match lava_core::media::classify_media(
                    asset.path.extension().unwrap_or_default(),
                    &[],
                ) {
                    Some(lava_core::media::MediaKind::StaticImage) => {
                        image(crate::platform::file_url(&asset.disk_path))
                            .size(px(36.))
                            .rounded_lg()
                            .into_element()
                    }
                    _ => lava_icon(LavaIcon::Attach, 24.).into_element(),
                };
                Some(
                    row_button(name.clone())
                        .role(AccessibilityRole::Checkbox)
                        .test_id(&format!("orphan-{name}"))
                        .accessibility_state(move || AccessibilityState {
                            checked: Some(if selected() {
                                Checked::True
                            } else {
                                Checked::False
                            }),
                            ..Default::default()
                        })
                        .on_press(move || {
                            confirm.set(false);
                            items.update(|rows| {
                                if let Some(r) = rows.get_mut(index) {
                                    r.selected = !r.selected
                                }
                            })
                        })
                        .min_h(px(64.))
                        .px_2()
                        .py_1()
                        .child(dynamic(move || {
                            lava_icon(
                                if selected() {
                                    LavaIcon::Done
                                } else {
                                    LavaIcon::Off
                                },
                                20.,
                            )
                            .text_color(primary)
                        }))
                        .child(thumb)
                        .child(
                            view()
                                .flex_1()
                                .gap_1()
                                .child(text(name).truncate().text_sm())
                                .child(
                                    text(format!("{size}{modified}"))
                                        .text_xs()
                                        .text_color(on_surface_variant),
                                )
                                .when(asset.recent_sync_protected, |v| {
                                    v.child(
                                        view()
                                            .self_start()
                                            .bg(tertiary_container)
                                            .text_color(on_tertiary_container)
                                            .rounded_lg()
                                            .px_2()
                                            .child(text("近期同步保护").text_xs()),
                                    )
                                }),
                        ),
                )
            })
        },
    )
    .keys(move || {
        items.with(|rows| {
            rows.iter()
                .map(|r| r.asset.path.clone())
                .collect::<Vec<_>>()
        })
    })
    .estimated_item_size(px(76.))
    .flex_1()
    .into_element()
}

pub fn orphan_cleanup_dialog(media: MediaStore) -> AnyElement {
    let state = media.state;
    let items = state.orphans;
    when(state.orphan_open, move || {
        let confirm = signal(false);
        let close = move || state.orphan_open.set(false);
        let android = os() == nsh_core::platform::Os::Android;
        let all = move || items.with(|rows| !rows.is_empty() && rows.iter().all(|r| r.selected));
        let action = if android {
            "删除所选"
        } else {
            "移入回收站"
        };
        let body = view()
            .gap_2()
            .h(|| px((window().height.0 - 80.).clamp(230., 480.)))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .child(typography("扫描孤立附件", TypographyToken::TitleLarge).flex_1())
                    .child(icon_action("关闭孤立附件", LavaIcon::Close, close)),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .child(
                        text(move || {
                            if state.orphan_scanning.get() {
                                "正在检查附件…".into()
                            } else {
                                items.with(|rows| {
                                    format!(
                                        "{} 项 · {}",
                                        rows.len(),
                                        file_size(rows.iter().map(|r| r.asset.size_bytes).sum())
                                    )
                                })
                            }
                        })
                        .flex_1()
                        .text_sm()
                        .text_color(on_surface_variant),
                    )
                    .child(
                        row_button("重新扫描")
                            .disabled(state.orphan_scanning)
                            .px_2()
                            .on_press(move || {
                                confirm.set(false);
                                media.open_orphan_scanner()
                            })
                            .child(text("重新扫描")),
                    )
                    .child(dynamic(move || {
                        let label = if all() { "取消全选" } else { "全选" };
                        row_button(label)
                            .disabled(move || items.with(Vec::is_empty))
                            .px_2()
                            .text_color(primary)
                            .on_press(move || {
                                let next = !all();
                                items.update(|v| {
                                    for row in v {
                                        row.selected = next
                                    }
                                });
                                confirm.set(false)
                            })
                            .child(text(label))
                    })),
            )
            .child(orphan_list(media, confirm))
            .child(when(confirm, || {
                text("删除后无法恢复，请确认所选附件。").text_color(error)
            }))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        row_button("取消")
                            .px_3()
                            .on_press(close)
                            .child(text("取消")),
                    )
                    .child(dynamic(move || {
                        let label = if confirm.get() {
                            "确认删除"
                        } else {
                            action
                        };
                        row_button(label)
                            .min_h(px(48.))
                            .px_3()
                            .text_color(error)
                            .disabled(move || {
                                state.busy.get()
                                    || state.orphan_scanning.get()
                                    || !items.with(|v| v.iter().any(|r| r.selected))
                            })
                            .on_press(move || {
                                if android && !confirm.get() {
                                    confirm.set(true)
                                } else {
                                    media.delete_selected()
                                }
                            })
                            .child(lava_icon(LavaIcon::Delete, 18.))
                            .child(text(label))
                    })),
            );
        modal("孤立附件", close, body.test_id("orphan-dialog"))
    })
    .into_element()
}
