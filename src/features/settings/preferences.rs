use super::*;
use lava_core::vault::IgnoreRules;
use nsh_base::SliderValue;

type SwitchSetting = (&'static str, fn(&mut VaultConfig) -> &mut bool);
fn switches(v: VaultStore, items: &[SwitchSetting]) -> AnyElement {
    view()
        .gap_1()
        .children(items.iter().map(|&(label, field)| {
            lava_switch(
                label,
                move || *field(&mut v.vault_config()),
                move |b| {
                    v.update_vault_config(|c| *field(c) = b);
                },
            )
        }))
        .into_element()
}
fn options<T: Copy + Eq + 'static>(
    v: VaultStore,
    label: &'static str,
    field: fn(&mut VaultConfig) -> &mut T,
    items: &[(T, &'static str)],
) -> AnyElement {
    view()
        .gap_2()
        .child(text(label))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .children(items.iter().map(|&(value, label)| {
                    choice_button(label, move || *field(&mut v.vault_config()) == value)
                        .flex_grow(1.)
                        .on_press(move || {
                            v.update_vault_config(|c| *field(c) = value);
                        })
                        .child(text(label).text_sm())
                })),
        )
        .into_element()
}
fn stepper(
    v: VaultStore,
    label: &'static str,
    value: impl Fn() -> String + 'static,
    change: fn(&mut TypographyConfig, i32),
) -> AnyElement {
    let step = |d, name: &str, glyph: &'static str| {
        row_button(format!("{name}{label}"))
            .justify_center()
            .on_press(move || {
                v.update_vault_config(|c| change(&mut c.typography, d));
            })
            .child(text(glyph))
    };
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(text(label).flex_1())
        .child(step(-1, "减小", "−"))
        .child(text(value).tabular_nums().text_center().min_w(px(64.)))
        .child(step(1, "增大", "+"))
        .into_element()
}
fn slider(
    v: VaultStore,
    label: &'static str,
    min: f64,
    max: f64,
    read: fn(&VaultConfig) -> f64,
    write: fn(&mut VaultConfig, f64),
) -> AnyElement {
    let value = nsh_core::element::linked_signal(move || read(&v.vault_config()));
    view()
        .gap_1()
        .child(text(move || {
            format!(
                "{label} · {}{}",
                value.get(),
                if max > 100. { " px" } else { "" }
            )
        }))
        .child(
            nsh_m3::slider()
                .accessibility_label(label)
                .min(min)
                .max(max)
                .step(if max > 100. { 8. } else { 1. })
                .value(move || Some(SliderValue::Single(value.get())))
                .on_change(move |n: &SliderValue| {
                    if let SliderValue::Single(x) = n {
                        value.set(*x)
                    }
                })
                .on_change_end(move |n: &SliderValue| {
                    if let SliderValue::Single(x) = n {
                        v.update_vault_config(|c| write(c, *x));
                    }
                })
                .min_h(px(48.)),
        )
        .into_element()
}
pub(super) fn editor(v: VaultStore) -> AnyElement {
    view()
        .gap_3()
        .child(heading("编辑器、排版与格式化"))
        .child(stepper(
            v,
            "阅读字号",
            move || format!("{} px", v.vault_config().typography.reading_font_size),
            |t, d| t.reading_font_size = t.reading_font_size.saturating_add_signed(d).clamp(10, 36),
        ))
        .child(stepper(
            v,
            "编辑器字号",
            move || format!("{} px", v.vault_config().typography.editor_font_size),
            |t, d| t.editor_font_size = t.editor_font_size.saturating_add_signed(d).clamp(10, 36),
        ))
        .child(stepper(
            v,
            "行高",
            move || format!("{:.2} ×", v.vault_config().typography.line_height),
            |t, d| t.line_height = ((t.line_height * 20.).round() + d as f32).clamp(20., 60.) / 20.,
        ))
        .child(slider(
            v,
            "阅读最大行宽",
            560.,
            960.,
            |c| c.typography.reading_max_width as f64,
            |c, x| c.typography.reading_max_width = x as u32,
        ))
        .child(options(
            v,
            "段落换行策略",
            |c| &mut c.formatting.dprint.text_wrap,
            &[
                (TextWrapMode::Maintain, "保持原样"),
                (TextWrapMode::Always, "自动折行"),
                (TextWrapMode::Never, "不折行"),
            ],
        ))
        .child(switches(
            v,
            &[
                ("保存时自动格式化", |c| {
                    &mut c.formatting.format_on_save
                }),
                ("中英文与数字自动加空格", |c| {
                    &mut c.formatting.cjk_spacing
                }),
                ("修正中文全角/半角标点", |c| {
                    &mut c.formatting.cjk_punctuation
                }),
            ],
        ))
        .child(hint("统一中文语境下的全角逗号与句号"))
        .child(switches(
            v,
            &[
                ("输入时实时中英加空格", |c| {
                    &mut c.editor.enhancements.cjk_auto_space_on_edit
                }),
                ("软换行", |c| &mut c.editor.soft_wrap),
                ("显示行号", |c| &mut c.editor.line_numbers),
                ("LaTeX 补全", |c| {
                    &mut c.editor.enhancements.latex_completion
                }),
                ("标注块补全", |c| {
                    &mut c.editor.enhancements.callout_completion
                }),
                ("路径补全", |c| {
                    &mut c.editor.enhancements.path_completion
                }),
                ("代码语言补全", |c| {
                    &mut c.editor.enhancements.code_lang_completion
                }),
                ("粘贴 URL 时创建链接", |c| {
                    &mut c.editor.enhancements.url_paste_link
                }),
                ("表格导航", |c| {
                    &mut c.editor.enhancements.table_navigation
                }),
            ],
        ))
        .into_element()
}
pub(super) fn media(v: VaultStore, nav: Navigation) -> AnyElement {
    view()
        .gap_3()
        .child(heading("媒体压缩与孤立附件"))
        .child(options(
            v,
            "静态图格式",
            |c| &mut c.media.static_image_format,
            &[
                (StaticImageFormat::Avif, "AVIF"),
                (StaticImageFormat::Webp, "WebP"),
            ],
        ))
        .child(slider(
            v,
            "压缩质量",
            50.,
            95.,
            |c| c.media.image_quality as f64,
            |c, x| c.media.image_quality = x as u8,
        ))
        .child(options(
            v,
            "长边上限",
            |c| &mut c.media.max_long_edge,
            &[
                (1280, "1280"),
                (1920, "1920"),
                (2560, "2560"),
                (0, "不缩放"),
            ],
        ))
        .child(hint("动图策略 · WebP 动图"))
        .child(hint("视频编码预设 · H.264 + AAC · CRF 23"))
        .child(options(
            v,
            "音频格式",
            |c| &mut c.media.audio_format,
            &[
                (AudioFormat::M4a, "M4A 128k"),
                (AudioFormat::Opus, "Opus 96k"),
            ],
        ))
        .child(switches(
            v,
            &[("桌面端自动压缩 assets-tmp", |c| {
                &mut c.media.auto_transcode_tmp_on_desktop
            })],
        ))
        .child(lava_outlined_button(
            "扫描孤立附件…",
            LavaIcon::Search,
            move || {
                nav.settings.set(None);
                v.media().open_orphan_scanner()
            },
        ))
        .into_element()
}
pub(super) fn vault(v: VaultStore) -> AnyElement {
    let pattern = signal(String::new());
    let add = move || {
        let value = pattern.get().trim().to_owned();
        if value.is_empty()
            || IgnoreRules::is_locked_builtin(&value)
            || v.vault_config().vault.ignore_patterns.contains(&value)
        {
            return;
        }
        if v.update_vault_config(|c| c.vault.ignore_patterns.push(value)) {
            pattern.set(String::new());
        }
    };
    view()
        .gap_3()
        .child(heading("忽略规则"))
        .child(
            view().flex_row().flex_wrap().gap_2().children(
                VaultSettings::default()
                    .ignore_patterns
                    .into_iter()
                    .map(|name| {
                        text(format!("🔒 {name}"))
                            .text_sm()
                            .rounded_lg()
                            .bg(surface_container_high)
                            .p_2()
                    }),
            ),
        )
        .child(dynamic(move || {
            view().flex_row().flex_wrap().gap_2().children(
                v.vault_config()
                    .vault
                    .ignore_patterns
                    .into_iter()
                    .filter(|p| !IgnoreRules::is_locked_builtin(p))
                    .map(move |p| {
                        row_button(format!("移除 {p}"))
                            .px_2()
                            .bg(secondary_container)
                            .text_color(on_secondary_container)
                            .child(text(format!("{p} ×")))
                            .on_press(move || {
                                v.update_vault_config(|c| {
                                    c.vault.ignore_patterns.retain(|s| s != &p)
                                });
                            })
                    }),
            )
        }))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    field("ignore-input", "自定义忽略规则", pattern)
                        .flex_1()
                        .on_submit(move |_: &str| add()),
                )
                .child(lava_tonal_button("添加", LavaIcon::Plus, add)),
        )
        .child(heading("Frontmatter"))
        .child(switches(
            v,
            &[
                ("新建笔记自动写入 date", |c| {
                    &mut c.frontmatter.auto_create_on_new_note
                }),
                ("保存时更新已有 Frontmatter 的 last-update", |c| {
                    &mut c.frontmatter.auto_update_last_update_existing_only
                }),
                ("为无 Frontmatter 笔记补全头部", |c| {
                    &mut c.frontmatter.add_frontmatter_to_plain_notes_on_save
                }),
                ("桌面端移至回收站", |c| {
                    &mut c.vault.use_trash_on_desktop
                }),
                ("删除前确认", |c| &mut c.vault.confirm_before_delete),
            ],
        ))
        .into_element()
}
