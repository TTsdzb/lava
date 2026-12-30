use super::*;
use lava_core::{
    syntax::{SyntaxEngine, SyntaxThemeProvider},
    theme::{extract_monet_seeds_from_bytes, extract_monet_seeds_from_file},
};

pub(super) fn section(v: VaultStore) -> AnyElement {
    let saved = computed(move || v.vault_config().theme.monet_seed);
    let hex = nsh_core::element::linked_signal(move || saved.get());
    let colors = signal(Vec::<RgbColor>::new());
    let status = signal(String::new());
    let override_on = move || {
        os() == nsh_core::platform::Os::Android && v.device_config().android_follow_wallpaper_color
    };
    let save = move |color: RgbColor| {
        if v.update_vault_config(|c| c.theme.monet_seed = color.to_hex()) {
            hex.set(color.to_hex())
        }
    };
    let pick = move || {
        spawn(async move {
            let result = if os() == nsh_core::platform::Os::Android {
                use nsh_core::picker::{PickFormat, PickRequest, PickedStatus};
                let mut request = PickRequest::new(false, 1);
                request.format = PickFormat::Current;
                let Some(file) = pick_images(request).await.into_iter().next() else {
                    return;
                };
                if file.status != PickedStatus::Read {
                    status.try_set("无法读取图片".into());
                    return;
                }
                status.try_set("正在提取颜色…".into());
                blocking(move || extract_monet_seeds_from_bytes(&file.data)).await
            } else {
                let file = match file_dialog().title("选择取色图片").open_file().await {
                    Ok(Some(p)) => p,
                    Ok(None) => return,
                    Err(e) => {
                        status.try_set(e);
                        return;
                    }
                };
                status.try_set("正在提取颜色…".into());
                blocking(move || extract_monet_seeds_from_file(&file)).await
            };
            match result {
                Ok(Ok(list)) => {
                    colors.try_set(list);
                    status.try_set("选择颜色以应用".into());
                }
                Ok(Err(e)) => {
                    status.try_set(e.to_string());
                }
                Err(e) => {
                    status.try_set(e.to_string());
                }
            }
        });
    };
    view()
        .gap_3()
        .child(heading("深浅外观模式"))
        .child(appearance_selector(
            move || v.vault_config().theme.appearance,
            move |mode| {
                v.update_vault_config(|c| c.theme.appearance = mode);
            },
        ))
        .child(heading("默认莫奈种子色"))
        .child(when(override_on, || hint("关闭「跟随壁纸取色」时生效")))
        .child(seed_selector(
            move || RgbColor::parse_hex(&v.vault_config().theme.monet_seed).map(m3_color_from_rgb),
            move |p| save(p.color()),
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text_field("monet-hex-input", "自定义 #RRGGBB")
                        .value(move || hex.get())
                        .flex_1()
                        .on_change(move |s: &str| {
                            hex.set(s.into());
                            if let Some(color) = RgbColor::parse_hex(s) {
                                save(color)
                            }
                        }),
                )
                .child(when(
                    move || {
                        hex.with(|s| {
                            RgbColor::parse_hex(s).is_some() && s.eq_ignore_ascii_case(&saved.get())
                        })
                    },
                    move || {
                        text(move || {
                            if override_on() {
                                "已保存"
                            } else {
                                "当前生效"
                            }
                        })
                        .text_sm()
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .bg(secondary_container)
                        .text_color(on_secondary_container)
                    },
                )),
        )
        .child(when(
            move || hex.with(|s| RgbColor::parse_hex(s).is_none()),
            || text("请输入 #RRGGBB 格式的颜色").text_color(error),
        ))
        .child(lava_outlined_button("从图片提色…", LavaIcon::Image, pick))
        .child(when(
            move || status.with(|s| !s.is_empty()),
            move || hint(move || status.get()),
        ))
        .child(dynamic(move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .children(colors.get().into_iter().map(move |c| {
                    row_button(c.to_hex())
                        .min_h(px(48.))
                        .px_2()
                        .on_press(move || save(c))
                        .child(view().size(px(28.)).bg(m3_color_from_rgb(c)).rounded_full())
                        .child(text(c.to_hex()))
                }))
        }))
        .child(when(|| WindowClass::current().wide(), move || themes(v)))
        .into_element()
}
pub(super) fn themes(v: VaultStore) -> AnyElement {
    view()
        .gap_2()
        .children(
            [(false, "浅色代码高亮主题"), (true, "深色代码高亮主题")].map(|(dark, label)| {
                let expanded = signal(false);
                let selected = move || {
                    let c = v.vault_config().theme;
                    if dark { c.syntax_dark } else { c.syntax_light }
                };
                view()
                    .child(
                        row_button(label)
                            .min_h(px(48.))
                            .expanded(move || Some(expanded.get()))
                            .on_press(move || expanded.update(|b| *b = !*b))
                            .child(text(label).flex_1())
                            .child(
                                text(move || {
                                    SyntaxEngine::shared()
                                        .resolve(&selected())
                                        .map_or_else(selected, |t| t.display_name.clone())
                                })
                                .text_color(primary)
                                .text_sm(),
                            )
                            .child(lava_icon(LavaIcon::Down, 18.)),
                    )
                    .child(when(expanded, move || {
                        view().flex_row().flex_wrap().gap_1().children(
                            SyntaxEngine::shared()
                                .list_themes()
                                .into_iter()
                                .map(|theme| {
                                    choice_button(theme.display_name.clone(), move || {
                                        selected() == theme.id
                                    })
                                    .test_id(&format!(
                                        "syntax-{}-{}",
                                        if dark { "dark" } else { "light" },
                                        theme.id
                                    ))
                                    .on_press(move || {
                                        v.update_vault_config(|c| {
                                            if dark {
                                                c.theme.syntax_dark = theme.id.clone()
                                            } else {
                                                c.theme.syntax_light = theme.id.clone()
                                            }
                                        });
                                        expanded.set(false);
                                    })
                                    .child(text(theme.display_name.clone()).text_sm())
                                }),
                        )
                    }))
            }),
        )
        .into_element()
}
