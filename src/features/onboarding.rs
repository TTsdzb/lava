use crate::{
    store::VaultStore,
    ui::{
        controls::*,
        icons::{LavaIcon, lava_icon},
        theme::*,
    },
};
use nsh_core::prelude::*;
use nsh_m3::theme::TypographyToken;
use std::{fs, path::PathBuf};

fn message(vault: VaultStore) -> AnyElement {
    typography(
        move || vault.toast_message().unwrap_or_default(),
        TypographyToken::BodyMedium,
    )
    .text_color(error)
    .into_element()
}

pub fn permission_card(vault: VaultStore) -> AnyElement {
    let details = "授权后可直接读写共享目录（如 /storage/emulated/0/Documents/Notes），可与 Syncthing 等外部工具协作。";
    lava_surface_card(
        view()
            .test_id("android-permission-card")
            .gap_4()
            .child(
                typography("访问共享笔记目录", TypographyToken::HeadlineSmall)
                    .role(AccessibilityRole::Header),
            )
            .child(typography(details, TypographyToken::BodyLarge).text_color(on_surface_variant))
            .child(lava_filled_button(
                "前往系统设置授权",
                LavaIcon::Open,
                move || vault.request_access(),
            ))
            .child(lava_outlined_button(
                "使用应用私有本地库",
                LavaIcon::BookOpen,
                move || vault.open_private(),
            ))
            .child(message(vault)),
    )
    .into_element()
}

pub fn recents(vault: VaultStore) -> AnyElement {
    let paths: Vec<_> = vault
        .device_config()
        .recent_vaults
        .into_iter()
        .filter(|p| p.is_dir())
        .take(8)
        .collect();
    if paths.is_empty() {
        return view().into_element();
    }
    view()
        .w_full()
        .gap_1()
        .child(typography("最近打开", TypographyToken::TitleSmall))
        .children(paths.into_iter().enumerate().map(|(i, path)| {
            let label = path.display().to_string();
            row_button(label.clone())
                .test_id(&format!("recent-vault-{i}"))
                .px_2()
                .on_press(move || vault.open_vault(path.clone()))
                .child(lava_icon(LavaIcon::Folder, 20.))
                .child(text(label).flex_1().truncate())
        }))
        .into_element()
}

// NSH's native folder dialog only returns filesystem paths on desktop.
// Android's shared files are browsed directly after permission is granted.
pub fn folder_browser(vault: VaultStore) -> AnyElement {
    let current = vault.storage.browser;
    let close = move || current.set(None);
    dynamic(move || {
        let dir = current.get()?;
        let base = vault.storage.shared_root.get()?;
        let parent = dir
            .parent()
            .filter(|p| p.starts_with(&base))
            .map(PathBuf::from);
        let directories = signal(Vec::new());
        let path = dir.clone();
        spawn(async move {
            let result = blocking(move || {
                let mut dirs = fs::read_dir(path)?
                    .filter_map(Result::ok)
                    .filter(|e| e.file_type().is_ok_and(|ty| ty.is_dir()))
                    .map(|e| e.path())
                    .collect::<Vec<_>>();
                dirs.sort();
                Ok::<_, std::io::Error>(dirs)
            })
            .await;
            match result {
                Ok(Ok(dirs)) => directories.set(dirs),
                _ => vault.workspace().toast("无法读取该目录。"),
            }
        });
        let rows = list(
            move || directories.with(Vec::len),
            move |cell| {
                dynamic(move || {
                    let path = directories.with(|dirs| dirs.get(cell.index()).cloned())?;
                    let name = path.file_name()?.to_string_lossy().into_owned();
                    Some(
                        row_button(name.clone())
                            .px_3()
                            .on_press(move || {
                                vault.workspace().dismiss();
                                current.set(Some(path.clone()));
                            })
                            .child(lava_icon(LavaIcon::Folder, 20.))
                            .child(text(name).flex_1().truncate()),
                    )
                })
            },
        )
        .estimated_item_size(px(48.))
        .flex_1();
        let body = view()
            .flex_1()
            .p_4()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .when_some(parent, |v, parent| {
                        v.child(icon_action("上一级目录", LavaIcon::Back, move || {
                            vault.workspace().dismiss();
                            current.set(Some(parent.clone()));
                        }))
                    })
                    .child(typography("选择已有文件夹…", TypographyToken::TitleLarge).flex_1())
                    .child(icon_action("取消选择", LavaIcon::Close, close)),
            )
            .child(text(dir.display().to_string()).text_color(on_surface_variant))
            .child(rows)
            .child(message(vault))
            .child(lava_filled_button(
                "打开知识库",
                LavaIcon::Folder,
                move || {
                    vault.open_vault(dir.clone());
                    if vault.root().as_ref() == Some(&dir) {
                        close();
                    }
                },
            ));
        Some(workspace_modal(
            "folder-browser",
            "选择知识库目录",
            close,
            body,
        ))
    })
}
