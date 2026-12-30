use super::*;
use crate::store::FontStore;
use lava_core::{commands::CommandRegistry, fonts::FontStatus};

pub(super) fn root(v: VaultStore, nav: Navigation) -> AnyElement {
    view()
        .gap_2()
        .child(heading("知识库目录"))
        .child(text(move || {
            v.root()
                .map_or_else(String::new, |p| p.display().to_string())
        }))
        .child(hint(move || {
            if v.root() == Some(crate::platform::private_vault_path()) {
                "应用私有本地库，卸载应用前请备份笔记。"
            } else {
                "直接读写共享目录，可与 Syncthing 等外部工具协作"
            }
        }))
        .child(
            when(
                move || v.storage.granted(),
                move || {
                    lava_outlined_button("切换知识库…", LavaIcon::Folder, move || {
                        nav.settings.set(None);
                        v.choose_folder();
                    })
                },
            )
            .otherwise(move || {
                lava_filled_button("前往系统设置授权", LavaIcon::Open, move || {
                    v.request_access()
                })
            }),
        )
        .into_element()
}
pub(super) fn local(v: VaultStore, nav: Navigation) -> AnyElement {
    view()
        .gap_3()
        .child(heading("本机设备与权限"))
        .child(root(v, nav))
        .when(os() == nsh_core::platform::Os::Android, |row| {
            row.child(lava_switch(
                "跟随系统壁纸动态莫奈取色",
                move || v.device_config().android_follow_wallpaper_color,
                move |on| {
                    let mut cfg = v.device_config();
                    cfg.android_follow_wallpaper_color = on;
                    v.save_device(cfg);
                },
            ))
            .child(hint("关闭后将回落使用 .lava.json 中的默认莫奈种子色"))
        })
        .child(font(v))
        .child(hint(move || {
            format!(
                "临时媒体队列 · assets-tmp · {} 项待压缩",
                v.pending_assets_tmp_count()
            )
        }))
        .into_element()
}
fn font(v: VaultStore) -> AnyElement {
    let Some(fonts) = use_context::<FontStore>() else {
        return text("字体服务不可用").into_element();
    };
    view()
        .gap_2()
        .child(heading("源码编辑器字体"))
        .child(hint(move || match fonts.status() {
            FontStatus::Missing => "Maple Mono NF CN · 未安装".to_owned(),
            FontStatus::CustomPath(path) => format!("自定义字体 · {}", path.display()),
            FontStatus::SystemInstalled(name) => format!("{name} · 系统已安装"),
            FontStatus::CachedLocal(_) => "Maple Mono NF CN · 已缓存至本机".into(),
        }))
        .child(when(
            move || fonts.progress().is_some(),
            move || hint(move || fonts.progress().unwrap_or_default()),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(when(
                    move || fonts.status() == FontStatus::Missing && !fonts.downloading(),
                    move || {
                        lava_tonal_button("一键下载", LavaIcon::Down, move || {
                            fonts.download_maple_mono(nsh_core::cache_dir())
                        })
                    },
                ))
                .child(lava_outlined_button(
                    "选择字体文件…",
                    LavaIcon::Folder,
                    move || fonts.pick(v),
                )),
        )
        .into_element()
}
#[cfg(not(target_os = "android"))]
fn ffmpeg(v: VaultStore) -> AnyElement {
    let path = computed(move || v.device_config().ffmpeg_path);
    let status = signal("正在检测 ffmpeg…".to_owned());
    effect(move || {
        let custom = path.get();
        spawn(async move {
            let resolved =
                blocking(move || lava_core::media::resolve_ffmpeg_path(custom.as_deref()))
                    .await
                    .ok()
                    .flatten();
            v.media().state.missing_ffmpeg.set(resolved.is_none());
            status.try_set(resolved.map_or_else(
                || "未配置，请选择本机 ffmpeg 可执行文件".into(),
                |p| p.display().to_string(),
            ));
        });
    });
    view()
        .gap_2()
        .child(heading("ffmpeg"))
        .child(when(
            move || v.media().missing_ffmpeg(),
            || text("未检测到系统 PATH 中的 ffmpeg").text_color(error),
        ))
        .child(hint(move || status.get()))
        .child(lava_filled_button(
            "手动选择路径…",
            LavaIcon::Folder,
            move || v.media().select_ffmpeg(),
        ))
        .into_element()
}
pub(super) fn tools(v: VaultStore) -> AnyElement {
    let body = view().gap_4();
    #[cfg(not(target_os = "android"))]
    let body = body.when(os() != nsh_core::platform::Os::Android, |b| {
        b.child(ffmpeg(v))
    });
    body.when(WindowClass::current() == WindowClass::Large, |b| {
        b.child(font(v))
    })
    .child(index(v))
    .child(heading("快捷键设置"))
    .child(shortcuts(v))
    .into_element()
}
pub(super) fn index(v: VaultStore) -> AnyElement {
    let s = v.search();
    view()
        .gap_2()
        .child(heading("全文索引"))
        .child(hint(move || {
            if s.indexing.get() {
                "正在建立索引…".into()
            } else if s.index_ready.get() {
                format!("索引就绪 · {} 篇笔记", v.note_count())
            } else {
                "索引尚未就绪".into()
            }
        }))
        .child(lava_outlined_button(
            "重建索引",
            LavaIcon::Reset,
            move || {
                if !s.indexing.get() {
                    v.start_index(true)
                }
            },
        ))
        .into_element()
}
pub(super) fn shortcuts(v: VaultStore) -> AnyElement {
    view()
        .test_id("shortcut-dialog")
        .gap_2()
        .child(hint("选择一项后按下新快捷键，按退格键清除。"))
        .children(CommandRegistry.all().iter().filter_map(move |cmd| {
            let key = cmd.shortcut_key?;
            let default = cmd.default_shortcut?;
            Some(
                view()
                    .key(key)
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .child(typography(cmd.label, TypographyToken::BodyMedium).flex_1())
                    .child(
                        lava_shortcut_input(cmd.label)
                            .test_id(&format!("shortcut-{key}"))
                            .value(move || Some(SharedString::from(v.shortcut_for(key, default))))
                            .on_change(move |s: &SharedString| v.set_shortcut(key, s.to_string())),
                    ),
            )
        }))
        .into_element()
}
