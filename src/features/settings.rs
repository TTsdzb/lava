//! Responsive settings use the same sections and write paths at every width.
mod appearance;
mod device;
mod preferences;
use super::search::Navigation;
use crate::{
    store::VaultStore,
    ui::{
        controls::*,
        icons::{LavaIcon, lava_icon},
        theme::*,
    },
};
use lava_core::{
    config::*,
    theme::{MonetSeedPreset, RgbColor},
};
use nsh_core::prelude::*;
use nsh_m3::theme::TypographyToken;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Appearance,
    Editor,
    Media,
    Vault,
    Device,
    Shortcuts,
}
use Page::*;
const PAGES: [(Page, &str); 5] = [
    (Appearance, "外观与莫奈主题"),
    (Editor, "编辑器、排版与格式化"),
    (Media, "媒体压缩与孤立附件"),
    (Vault, "知识库与 Frontmatter"),
    (Device, "本机工具与快捷键"),
];
const TABLET: [(Page, &str); 2] = [
    (Device, "本机设备与权限"),
    (Appearance, "知识库共享设置 (.lava.json)"),
];

pub fn open(nav: Navigation) {
    nav.settings
        .set(Some(if WindowClass::current() == WindowClass::Large {
            Appearance
        } else {
            Device
        }))
}
pub fn back(nav: Navigation) {
    if !WindowClass::current().wide() && nav.settings.get().is_some_and(|p| p != Device) {
        nav.settings.set(Some(Device))
    } else {
        nav.settings.set(None)
    }
}

pub fn dialog(v: VaultStore, nav: Navigation) -> AnyElement {
    let close = move || nav.settings.set(None);
    dynamic(move || {
        let page = nav.settings.get()?;
        let class = WindowClass::current();
        let large = class == WindowClass::Large;
        let mobile = !class.wide();
        let back = move || back(nav);
        let title = if page == Shortcuts {
            "快捷键设置"
        } else if mobile && page == Appearance {
            "外观与莫奈主题"
        } else {
            "设置"
        };
        let menu = if large { &PAGES[..] } else { &TABLET[..] };
        let heading = view()
            .flex_row()
            .items_center()
            .px_3()
            .py_2()
            .gap_2()
            .when(mobile && page != Device, |v| {
                v.child(icon_action("返回设置", LavaIcon::Back, back))
            })
            .child(typography(title, TypographyToken::TitleLarge).flex_1())
            .child(icon_action(
                if page == Shortcuts {
                    "关闭快捷键设置"
                } else {
                    "关闭设置"
                },
                LavaIcon::Close,
                close,
            ));
        let body = untracked(|| match (class, page) {
            (_, Shortcuts) => device::shortcuts(v),
            (WindowClass::Large, Appearance) => appearance::section(v),
            (WindowClass::Large, Editor) => preferences::editor(v),
            (WindowClass::Large, Media) => preferences::media(v, nav),
            (WindowClass::Large, Vault) => view()
                .gap_4()
                .child(device::root(v, nav))
                .child(preferences::vault(v))
                .into_element(),
            (WindowClass::Large, Device) => device::tools(v),
            (WindowClass::Expanded, Device) => view()
                .gap_4()
                .child(device::local(v, nav))
                .child(device::tools(v))
                .into_element(),
            (WindowClass::Expanded, _) => view()
                .gap_6()
                .child(appearance::section(v))
                .child(preferences::editor(v))
                .child(preferences::media(v, nav))
                .child(preferences::vault(v))
                .into_element(),
            (_, Appearance) => appearance::section(v),
            _ => mobile_home(v, nav),
        });
        let main = view()
            .flex_1()
            .child(heading)
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .when(!mobile, |row| {
                        row.child(
                            view()
                                .w(px(252.))
                                .p_3()
                                .gap_2()
                                .bg(surface_container_low)
                                .children(menu.iter().map(|&(target, name)| {
                                    let section = match page {
                                        Shortcuts | Device => Device,
                                        _ if !large => Appearance,
                                        _ => page,
                                    };
                                    let active = section == target;
                                    choice_button(name, move || active)
                                        .test_id(&format!("settings-{target:?}"))
                                        .min_h(px(48.))
                                        .justify_start()
                                        .on_press(move || nav.settings.set(Some(target)))
                                        .child(text(name).text_sm())
                                })),
                        )
                    })
                    .child(
                        scroll()
                            .key(format!("{class:?}-{page:?}"))
                            .flex_1()
                            .child(view().p_4().gap_4().child(body)),
                    ),
            )
            .child(when(
                move || v.toast_message().is_some(),
                move || {
                    view()
                        .flex_row()
                        .items_center()
                        .px_3()
                        .bg(surface_container_high)
                        .child(text(move || v.toast_message().unwrap_or_default()).flex_1())
                        .child(icon_action(
                            "关闭设置提示",
                            LavaIcon::Close,
                            move || v.workspace().dismiss(),
                        ))
                },
            ));
        Some(workspace_modal("settings-center", "设置", back, main))
    })
}
fn mobile_home(v: VaultStore, nav: Navigation) -> AnyElement {
    let link = |label: &'static str, info: fn(ThemeConfig) -> String| {
        row_button(label)
            .h(px(52.))
            .px_2()
            .on_press(move || nav.settings.set(Some(Appearance)))
            .child(text(move || format!("{label} · {}", info(v.vault_config().theme))).flex_1())
            .child(lava_icon(LavaIcon::Next, 20.))
    };
    view()
        .gap_4()
        .child(device::local(v, nav))
        .child(heading("知识库设置（写入 .lava.json）"))
        .child(link("深浅外观模式", |cfg| {
            match cfg.appearance {
                AppearanceMode::System => "跟随系统",
                AppearanceMode::Light => "浅色",
                AppearanceMode::Dark => "深色",
            }
            .into()
        }))
        .child(link("默认莫奈种子色", |cfg| {
            let label = MonetSeedPreset::ALL
                .into_iter()
                .find(|p| Some(p.color()) == RgbColor::parse_hex(&cfg.monet_seed))
                .map_or("自定义", |p| p.label());
            format!("{label} {}", cfg.monet_seed)
        }))
        .child(appearance::themes(v))
        .child(preferences::editor(v))
        .child(preferences::media(v, nav))
        .child(preferences::vault(v))
        .child(heading("快捷键设置"))
        .child(device::shortcuts(v))
        .child(device::index(v))
        .into_element()
}
fn heading(label: &'static str) -> AnyElement {
    typography(label, TypographyToken::TitleMedium)
        .text_color(primary)
        .into_element()
}
fn hint(label: impl IntoReactive<SharedString>) -> AnyElement {
    typography(label, TypographyToken::BodyMedium)
        .text_color(on_surface_variant)
        .into_element()
}
