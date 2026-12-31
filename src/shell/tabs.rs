use super::*;
use lava_core::links::VaultPath;

/// Buffer edits only affect the strip when the saved state changes.
pub(super) fn strip(ws: WorkspaceStore) -> AnyElement {
    let paths = computed(move || {
        ws.tabs()
            .into_iter()
            .map(|tab| (tab.path, tab.dirty))
            .collect::<Vec<_>>()
    });
    view()
        .test_id("tab-strip")
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            scroll()
                .test_id("tab-scroll")
                .horizontal()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(dynamic(move || {
                    view().flex_row().items_center().gap_1().h_full().children(
                        paths
                            .get()
                            .into_iter()
                            .map(|(path, dirty)| tab(ws, path, dirty)),
                    )
                })),
        )
        .child(dynamic(move || {
            let entries = paths.get();
            (entries.len() > 1).then(|| view().flex_shrink(0.).child(overflow(ws, entries)))
        }))
        .into_element()
}

fn tab(ws: WorkspaceStore, path: VaultPath, dirty: bool) -> AnyElement {
    let name = path.file_name().unwrap_or_default().to_owned();
    let label = format!("关闭 {name}");
    let active = ws.active_tab().as_ref() == Some(&path);
    let target = path.clone();
    let middle_path = path.clone();
    view()
        .key(path.as_str().to_string())
        .test_id(&format!("tab-item-{}", path.as_str()))
        .flex_shrink(0.)
        .flex_row()
        .items_center()
        .rounded_lg()
        .style_when(
            || !reduce_motion(),
            |s| s.transition_colors().ease_spring(fast_effects()),
        )
        .on_aux_click(move |e: &AuxClickEvent| {
            if e.button == AuxClickButton::Middle {
                ws.close_tab(&middle_path);
            }
        })
        .when(active, |v| {
            v.bg(secondary_container)
                .text_color(on_secondary_container)
                .hover(|s| s.bg(|| secondary_container().opacity(0.92)))
        })
        .when(!active, |v| {
            v.hover(|s| s.bg(|| primary().opacity(0.08)))
                .active(|s| s.bg(|| primary().opacity(0.14)))
        })
        .child(
            nsh_base::button()
                .accessibility_label(format!("标签页 · {name}"))
                .test_id(&format!("tab-{}", path.as_str()))
                .selected(active)
                .min_h(target_size)
                .min_w(target_size)
                .flex_row()
                .items_center()
                .gap_2()
                .rounded_lg()
                .pl_3()
                .pr_1()
                .max_w(px(180.))
                .overflow_hidden()
                .focus_visible(|s| s.outline(px(2.)).outline_color(primary))
                .on_press(move || ws.open_note(target.clone()))
                .child(
                    text(name)
                        .test_id(&format!("tab-title-{}", path.as_str()))
                        .text_sm()
                        .flex_shrink(1.)
                        .min_w(px(0.))
                        .truncate(),
                )
                .when(dirty, |b| {
                    b.child(
                        view()
                            .test_id(&format!("dirty-{}", path.as_str()))
                            .label("未保存")
                            .size(px(6.))
                            .flex_shrink(0.)
                            .rounded_full()
                            .bg(primary),
                    )
                }),
        )
        .child(icon_action(label, LavaIcon::Close, move || {
            ws.close_tab(&path)
        }))
        .into_element()
}

fn overflow(ws: WorkspaceStore, entries: Vec<(VaultPath, bool)>) -> AnyElement {
    let active = ws.active_tab();
    nsh_m3::menu()
        .trigger(
            row_button("所有标签页")
                .test_id("tab-overflow-menu")
                .justify_center()
                .rounded_full()
                .child(lava_icon(LavaIcon::Down, 22.)),
        )
        .children(entries.into_iter().map(|(path, dirty)| {
            let selected = active.as_ref() == Some(&path);
            let name = path.as_str().trim_start_matches('/');
            let label = if dirty {
                format!("{name} · 未保存")
            } else {
                name.to_owned()
            };
            nsh_m3::menu_item()
                .test_id(&format!("overflow-{}", path.as_str()))
                .min_h(px(48.))
                .label(label)
                .checked(Some(selected))
                .when(selected, |m| {
                    m.leading_icon(lava_icon(LavaIcon::Check, 20.))
                })
                .on_select(move || ws.open_note(path.clone()))
        }))
        .child(nsh_m3::menu_divider())
        .child(
            nsh_m3::menu_item()
                .min_h(px(48.))
                .label("关闭其他标签页")
                .on_select(move || ws.close_other_tabs()),
        )
        .into_element()
}
