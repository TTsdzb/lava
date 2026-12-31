//! Native entry and first-launch workspace.
mod features;
pub mod platform;
mod shell;
pub mod store;
pub mod ui;

use lava_core::{
    config::{AppearanceMode, DeviceConfig},
    theme::MonetSeedPreset,
};
use nsh_core::{
    desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes},
    element::desktop::window as app_window,
    prelude::*,
};
use nsh_m3::theme::{TypographyToken, theme, theme_provider};
use store::{FontStore, ThemeStore, VaultStore};
use ui::{controls::*, icons::LavaIcon, theme::*};

#[native_module("lava/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// Main Lava window, or the single native surface on mobile.
#[component]
pub fn App() -> impl IntoElement {
    app_with_storage(
        platform::storage_permission_status,
        platform::shared_storage_root(),
    )
}

/// An engine-local probe keeps permission simulations independent across headless apps.
pub fn app_with_storage(
    probe: fn() -> platform::StoragePermissionStatus,
    shared_root: Option<std::path::PathBuf>,
) -> impl IntoElement {
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(TITLE_BAR_HEIGHT));
    let mut attributes = WindowAttributes::default();
    attributes.title = Some("Lava".into());
    attributes.title_bar = Some(bar);
    attributes.close_on_press = Some(false);
    attributes.min_size = Some(Some(size(px(360.0), px(480.0))));
    app_window()
        .id("main")
        .default_size(size(px(1280.0), px(820.0)))
        .restore_bounds(true)
        .attributes(attributes)
        .content(move || {
            let device = data_dir()
                .and_then(|dir| match DeviceConfig::load(&dir.join("device.json")) {
                    Ok(cfg) => Some(cfg),
                    Err(err) => {
                        log::warn!("failed to load device.json in {}: {err}", dir.display());
                        None
                    }
                })
                .unwrap_or_default();
            provide_context(FontStore::new(device.custom_editor_font_path.clone()));
            let vault = VaultStore::with_storage(device, probe, shared_root.clone());
            let win = nsh_core::element::desktop::current_window();
            let ws = vault.workspace();
            win.clone().on_close_press(move |_| {
                if ws.save_all() {
                    win.close()
                }
            });
            nsh_core::element::desktop::on_quit_request(move || {
                if ws.save_all() {
                    nsh_core::element::desktop::quit()
                } else {
                    nsh_core::element::desktop::cancel_quit_request()
                }
            });
            let store = vault.theme;
            untracked(|| vault.startup());
            // The engine can drain startup wakes before polling the tasks created above.
            let first_frame = next_frame();
            spawn(async move {
                let _ = first_frame.await;
            });
            provide_context(vault);
            provide_context(vault.media());
            provide_context(store);
            effect(move || {
                set_color_scheme(match store.appearance() {
                    AppearanceMode::System => Appearance::System,
                    AppearanceMode::Light => Appearance::Light,
                    AppearanceMode::Dark => Appearance::Dark,
                });
            });
            theme_provider()
                .seed(move || {
                    Some(store.active_seed_color().unwrap_or_else(|| {
                        m3_color_from_rgb(MonetSeedPreset::LavaTerracotta.color())
                    }))
                })
                .flex_1()
                .child(theme_transition(workbench()))
        })
}

// This component mounts inside the provider, so theme() reads its scoped palette.
#[component]
fn Workbench() -> impl IntoElement {
    let (Some(vault), Some(store), Some(fonts)) = (
        use_context::<VaultStore>(),
        use_context::<ThemeStore>(),
        use_context::<FontStore>(),
    ) else {
        return text("无法初始化工作区。").into_element();
    };
    effect(move || sync_nsh_base_tokens(&theme(), &fonts.editor_font_family()));
    view()
        .flex_1()
        .child(dynamic(move || {
            let root = vault.root();
            let denied = vault.needs_permission();
            untracked(|| {
                if root.is_some() && !denied {
                    shell::workspace(vault, store)
                } else {
                    let intro = if denied {
                        features::onboarding::permission_card(vault)
                    } else {
                        welcome_actions(vault).into_element()
                    };
                    responsive_layout(intro).into_element()
                }
            })
        }))
        .child(features::onboarding::folder_browser(vault))
        .into_element()
}

fn welcome_actions(vault: VaultStore) -> impl IntoElement {
    let actions = view()
        .w_full()
        .gap_2()
        .items_center()
        .child(lava_filled_button(
            "打开知识库",
            LavaIcon::Folder,
            move || vault.choose_folder(),
        ))
        .child(features::onboarding::recents(vault))
        .child(
            typography(
                move || vault.toast_message().unwrap_or_default(),
                TypographyToken::BodyMedium,
            )
            .min_h(px(20.0))
            .text_color(on_surface_variant),
        );

    lava_empty_state(
        LavaIcon::BookOpen,
        "欢迎使用 Lava",
        "选择一个本地文件夹，存放你的 Markdown 笔记。",
        actions,
    )
}

fn responsive_layout(intro: impl IntoElement) -> impl IntoElement {
    view()
        .flex_1()
        .p_safe_area()
        .text_color(on_surface)
        .child(lava_title_bar())
        .child(
            scroll().flex_1().child(
                view()
                    .min_h(|| {
                        let insets = safe_area();
                        px(
                            (window().height.0 - TITLE_BAR_HEIGHT - insets.top.0 - insets.bottom.0)
                                .max(0.0),
                        )
                    })
                    .px_4()
                    .py_6()
                    .items_center()
                    .justify_center()
                    .child(
                        view()
                            .test_id("welcome")
                            .w_full()
                            .max_w(px(500.))
                            .child(intro),
                    ),
            ),
        )
}

fn theme_transition(content: impl IntoElement) -> AnyElement {
    use nsh_core::{TransitionFallback, shader::TransitionKey};
    shader_transition()
        .flex_1()
        .value(move || TransitionKey::Bool(!reduce_motion() && dark()))
        .duration(std::time::Duration::from_millis(480))
        .fallback(TransitionFallback::Fade)
        .child(content)
        .into_element()
}
