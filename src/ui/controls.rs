use super::{
    icons::{LavaIcon, lava_icon},
    theme::*,
};
use lava_core::{config::AppearanceMode, theme::MonetSeedPreset};
use nsh_core::{
    keymap::{OverFocused, When},
    prelude::*,
};
use nsh_m3::{
    ButtonSize, ButtonVariant,
    theme::{ColorRole, ShapeToken, TypographyToken, design},
};

pub fn typography(label: impl IntoReactive<SharedString>, token: TypographyToken) -> Text {
    text(label).state_inline_style(move || design(|d| d.text_style(token).style()))
}

pub const TITLE_BAR_HEIGHT: f32 = 44.0;

pub fn lava_title_bar() -> impl IntoElement {
    nsh_base::title_bar()
        .test_id("title-bar")
        .h(px(TITLE_BAR_HEIGHT))
        .bg(|| nsh_base::theme().background)
        .child(
            view()
                .px_5()
                .flex_row()
                .gap_2()
                .items_center()
                .child(lava_icon(LavaIcon::Volcano, 24.0).text_color(primary))
                .child(typography("Lava", TypographyToken::TitleMedium)),
        )
}

fn action(
    id: Option<&str>,
    label: &'static str,
    icon: LavaIcon,
    variant: ButtonVariant,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    nsh_m3::button()
        .when_some(id, |b, id| b.test_id(id))
        .variant(variant)
        .label(label)
        .leading_icon(lava_icon(icon, 20.0))
        .size(Some(ButtonSize::Custom(48.0)))
        .style_when(reduce_motion, |s| s.transition_none())
        .ripple(|| Some(!reduce_motion()))
        .on_press(press)
}

pub fn lava_filled_button(
    label: &'static str,
    icon: LavaIcon,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    action(None, label, icon, ButtonVariant::Filled, press)
}
pub fn lava_tonal_button(
    label: &'static str,
    icon: LavaIcon,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    action(None, label, icon, ButtonVariant::Tonal, press)
}
pub fn lava_outlined_button(
    label: &'static str,
    icon: LavaIcon,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    action(None, label, icon, ButtonVariant::Outlined, press)
}

pub fn empty_note_button(press: impl Fn() + 'static) -> impl IntoElement {
    action(
        Some("empty-vault-new-note"),
        "新建笔记",
        LavaIcon::Plus,
        ButtonVariant::Filled,
        press,
    )
}

pub fn edit_fab(
    id: &str,
    label: &'static str,
    press: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    row_button(label)
        .test_id(id)
        .size(px(56.))
        .rounded_2xl()
        .justify_center()
        .bg(primary_container)
        .text_color(on_primary_container)
        .hover(|s| s.bg(|| primary_container().opacity(0.92)))
        .active(|s| s.bg(|| primary_container().opacity(0.84)))
        .on_press(press)
        .child(lava_icon(LavaIcon::Edit, 24.))
}

pub fn lava_icon_button(
    label: &'static str,
    icon: LavaIcon,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    nsh_m3::icon_button()
        .accessibility_label(label)
        .size(Some(ButtonSize::Custom(48.0)))
        .style_when(reduce_motion, |s| s.transition_none())
        .ripple(|| Some(!reduce_motion()))
        .on_press(press)
        .child(lava_icon(icon, 24.0))
}

pub fn lava_surface_card(content: impl IntoElement) -> impl IntoElement {
    nsh_m3::card()
        .shape(ShapeToken::ExtraLarge)
        .container_color(ColorRole::SurfaceContainerLow)
        .child(
            view()
                .p_6()
                .gap_6()
                .style_when(
                    || WindowClass::current() == WindowClass::Compact,
                    |s| s.p_4(),
                )
                .child(content),
        )
}

pub fn lava_badge(label: &'static str) -> impl IntoElement {
    nsh_m3::badge()
        .inline(true)
        .label(label)
        .accessibility_label(label)
        .container_color(ColorRole::PrimaryContainer)
        .content_color(ColorRole::OnPrimaryContainer)
}

pub fn lava_empty_state(
    icon: LavaIcon,
    title: &'static str,
    body: &'static str,
    actions: impl IntoElement,
) -> impl IntoElement {
    view()
        .gap_6()
        .items_center()
        .child(
            view()
                .size(px(88.0))
                .rounded_full()
                .bg(primary_container)
                .text_color(on_primary_container)
                .style_when(
                    || !reduce_motion(),
                    |s| s.transition_colors().ease_spring(effects()),
                )
                .items_center()
                .justify_center()
                .child(lava_icon(icon, 44.0)),
        )
        .child(
            view()
                .gap_2()
                .items_center()
                .child(
                    typography(title, TypographyToken::HeadlineMedium)
                        .role(AccessibilityRole::Header)
                        .text_center(),
                )
                .child(
                    typography(body, TypographyToken::BodyLarge)
                        .text_color(on_surface_variant)
                        .text_center(),
                ),
        )
        .child(actions)
}

fn choice(
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    choose: impl Fn() + 'static,
) -> nsh_base::RadioElement {
    nsh_base::radio()
        .accessibility_label(label)
        .checked(selected)
        .on_change(move |_: &bool| choose())
        .flex_1()
        .min_h(px(48.0))
        .flex_row()
        .items_center()
        .justify_center()
        .style_when(
            || !reduce_motion(),
            |s| s.transition_colors().ease_spring(fast_effects()),
        )
        .hover(|s| s.bg(|| primary().opacity(0.08)))
        .active(|s| s.bg(|| primary().opacity(0.10)))
        .focus_visible(|s| {
            s.outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(primary)
        })
}

pub fn appearance_selector(
    current: impl Fn() -> AppearanceMode + Copy + 'static,
    select: impl Fn(AppearanceMode) + Copy + 'static,
) -> impl IntoElement {
    use AppearanceMode::*;
    let options = [(System, "跟随系统"), (Light, "浅色"), (Dark, "深色")];
    let width = signal(0.0);
    let x = move || {
        width.get()
            * match current() {
                System => 0.0,
                Light => 1.0,
                Dark => 2.0,
            }
    };
    nsh_base::radio_group()
        .accessibility_label("深浅外观模式")
        .flex_row()
        .rounded_full()
        .bg(surface_container_high)
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0 / 3.0))
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .h_full()
                .w(move || px(width.get()))
                .rounded_full()
                .bg(secondary_container)
                .translate_x(move || px(x()))
                .style_when(
                    || !reduce_motion(),
                    |s| s.transition_transform().ease_spring(spatial()),
                ),
        )
        .children(options.map(|(mode, label)| {
            let selected = move || current() == mode;
            choice(label, selected, move || select(mode))
                .rounded_full()
                .gap_1()
                .text_color(move || {
                    if selected() {
                        on_secondary_container()
                    } else {
                        on_surface_variant()
                    }
                })
                .child(when(selected, || lava_icon(LavaIcon::Check, 16.0)))
                .child(typography(label, TypographyToken::LabelLarge))
        }))
}

pub fn seed_selector(
    current: impl Fn() -> Option<nsh_core::Color> + Copy + 'static,
    select: impl Fn(MonetSeedPreset) + Copy + 'static,
) -> impl IntoElement {
    let tile = move |preset: MonetSeedPreset| {
        let swatch = m3_color_from_rgb(preset.color());
        let selected = move || current() == Some(swatch);
        choice(preset.label(), selected, move || select(preset))
            .min_h(px(68.0))
            .rounded(|| px(design(|d| d.shapes.radius(ShapeToken::Large, 68.0))))
            .border(px(1.0))
            .border_color(move || {
                if selected() {
                    primary()
                } else {
                    outline_variant()
                }
            })
            .bg(move || {
                if selected() {
                    primary_container()
                } else {
                    surface()
                }
            })
            .text_color(move || {
                if selected() {
                    on_primary_container()
                } else {
                    on_surface()
                }
            })
            .gap_2()
            .child(view().size(px(28.0)).rounded_full().bg(swatch))
            .child(
                view()
                    .child(typography(preset.label(), TypographyToken::LabelLarge))
                    .child(
                        typography(preset.color().to_hex(), TypographyToken::LabelMedium)
                            .text_color(on_surface_variant),
                    ),
            )
            .child(
                lava_icon(LavaIcon::Check, 16.0)
                    .scale(move || if selected() { 1.0_f32 } else { 0.0 })
                    .style_when(
                        || !reduce_motion(),
                        |s| s.transition_transform().ease_spring(spatial()),
                    ),
            )
    };
    let [a, b, c, d] = MonetSeedPreset::ALL;
    nsh_base::radio_group()
        .accessibility_label("默认莫奈种子色")
        .gap_2()
        .child(view().flex_row().gap_2().child(tile(a)).child(tile(b)))
        .child(view().flex_row().gap_2().child(tile(c)).child(tile(d)))
}

/// Common keyboard, pointer and touch feedback for compact workspace actions.
pub fn row_button(label: impl Into<SharedString>) -> nsh_base::ButtonElement {
    nsh_base::button()
        .accessibility_label(label.into())
        .min_h(target_size)
        .min_w(target_size)
        .flex_row()
        .items_center()
        .gap_2()
        .rounded_lg()
        .style_when(
            || !reduce_motion(),
            |s| s.transition_colors().ease_spring(fast_effects()),
        )
        .hover(|s| s.bg(|| primary().opacity(0.08)))
        .active(|s| s.bg(|| primary().opacity(0.14)))
        .focus_visible(|s| s.outline(px(2.)).outline_color(primary))
}

pub fn icon_action(
    label: impl Into<SharedString>,
    icon: LavaIcon,
    press: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    row_button(label)
        .justify_center()
        .rounded_full()
        .on_press(press)
        .child(lava_icon(icon, 20.))
}

pub(crate) fn shortcut(key: &str, action: impl Fn() + 'static) {
    let options = KeyOptions {
        when: When::Always,
        over_focused: OverFocused::Always,
        ..Default::default()
    };
    on_key_with(key, options, move |_| action());
}

pub fn lava_shortcut_input(label: &'static str) -> nsh_base::ShortcutInputElement {
    nsh_base::shortcut_input()
        .accessibility_label(label)
        .placeholder("未设置")
        .min_h(target_size)
        .min_w(px(128.))
        .px_3()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .border_1()
        .border_color(outline_variant)
        .bg(surface)
        .text_color(on_surface)
        .style_when(
            || !reduce_motion(),
            |s| s.transition_colors().ease_spring(fast_effects()),
        )
        .hover(|s| s.bg(surface_container))
        .active(|s| s.bg(secondary_container))
        .focus(|s| {
            s.outline(px(2.))
                .outline_color(primary)
                .bg(primary_container)
                .text_color(on_primary_container)
        })
        .disabled_style(|s| s.opacity(0.38))
}

pub fn palette_modal(
    id: &'static str,
    label: &'static str,
    close: impl Fn() + Copy + 'static,
    body: impl IntoElement,
) -> AnyElement {
    nsh_base::dialog()
        .test_id(id)
        .label(label)
        .on_cancel(close)
        .child(
            view()
                .flex_1()
                .p_4()
                .pb_keyboard()
                .justify_center()
                .items_center()
                .child(
                    view()
                        .test_id("palette-backdrop")
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .w_full()
                        .h_full()
                        .bg(|| scrim().opacity(0.32))
                        .on_press(move |_: &()| close()),
                )
                .child(
                    view()
                        .test_id("palette-surface")
                        .w_full()
                        .max_w(px(620.))
                        .max_h(|| px((window().height.0 - 48.).max(180.)))
                        .p_4()
                        .gap_3()
                        .rounded(px(28.))
                        .border_1()
                        .border_color(outline_variant)
                        .bg(surface_container_high)
                        .text_color(on_surface)
                        .child(body),
                ),
        )
        .into_element()
}

pub fn palette_row(entry: &nsh_base::CommandEntry) -> AnyElement {
    let mut row = view()
        .flex_row()
        .gap_2()
        .items_center()
        .min_h(target_size)
        .px_3()
        .child(
            typography(entry.label.clone(), TypographyToken::BodyMedium)
                .flex_1()
                .truncate(),
        );
    if let Some(keys) = &entry.shortcut_label {
        row = row.child(
            typography(keys.clone(), TypographyToken::LabelSmall)
                .rounded(px(8.))
                .border_1()
                .border_color(outline_variant)
                .bg(surface)
                .text_color(on_surface_variant)
                .px_2()
                .py_1(),
        )
    } else if let Some(path) = entry.keywords.first() {
        row = row.child(
            typography(path.clone(), TypographyToken::LabelSmall)
                .text_color(on_surface_variant)
                .max_w(|| px((window().width.0 * 0.35).min(260.)))
                .truncate(),
        )
    }
    row.into_element()
}

pub fn lava_command() -> nsh_base::CommandElement {
    nsh_base::command()
        .search_bar_class("min-h-[48px] px-3 rounded-xl bg-background border border-border")
        .search_class("flex-1 text-base text-foreground")
        .list_class("max-h-[360px] mt-2")
        .item_class(concat!(
            "rounded-xl focus:bg-secondary-container focus:text-on-secondary-container ",
            "hover:bg-muted active:bg-primary-container disabled:opacity-40"
        ))
        .group_class("px-3 py-2 text-xs text-muted-foreground")
        .separator_class("h-px bg-border my-1")
        .render_item(palette_row)
}

pub fn file_size(bytes: u64) -> String {
    match bytes {
        0..1024 => "<1 KB".into(),
        1024..1048576 => format!("{:.0} KB", bytes as f64 / 1024.),
        _ => format!("{:.1} MB", bytes as f64 / 1048576.),
    }
}

pub fn field(id: &str, label: &'static str, value: Signal<String>) -> nsh_base::Input {
    text_field(id, label)
        .value(move || value.get())
        .on_change(move |s: &str| value.set(s.to_owned()))
}

pub fn text_field(id: &str, label: &'static str) -> nsh_base::Input {
    nsh_base::input()
        .test_id(id)
        .label(label)
        .placeholder(label)
        .min_h(px(48.))
        .px_3()
        .rounded_lg()
        .bg(surface)
        .border_1()
        .border_color(outline_variant)
        .focus(|s| s.border_color(primary))
}
pub fn choice_button(
    label: impl Into<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
) -> nsh_base::ButtonElement {
    row_button(label)
        .selected(selected)
        .justify_center()
        .px_2()
        .rounded_lg()
        .style_when(selected, |s| {
            s.bg(secondary_container).text_color(on_secondary_container)
        })
}
pub fn workspace_modal(
    id: &str,
    label: &'static str,
    close: impl Fn() + Copy + 'static,
    body: impl IntoElement,
) -> AnyElement {
    nsh_base::dialog()
        // Settings can pop a subpage without removing the native modal.
        .close_on_escape(false)
        .test_id(id)
        .label(label)
        .on_cancel(close)
        .child(
            view()
                .flex_1()
                .p_safe_area()
                .pb_keyboard()
                .bg(|| scrim().opacity(0.36))
                .style_when(|| WindowClass::current().wide(), |s| s.p_6())
                .child(
                    view()
                        .flex_1()
                        .overflow_hidden()
                        .bg(surface)
                        .text_color(on_surface)
                        .style_when(|| WindowClass::current().wide(), |s| s.rounded(px(24.)))
                        .child(body),
                ),
        )
        .into_element()
}

pub fn lava_switch(
    label: &'static str,
    read: impl Fn() -> bool + Copy + 'static,
    change: impl Fn(bool) + 'static,
) -> AnyElement {
    nsh_base::switch()
        .accessibility_label(label)
        .checked(read)
        .flex_row_reverse()
        .min_h(px(48.))
        .items_center()
        .gap_3()
        .rounded_lg()
        .hover(|s| s.bg(|| primary().opacity(0.08)))
        .active(|s| s.bg(|| primary().opacity(0.14)))
        .focus_visible(|s| s.outline(px(2.)).outline_color(primary))
        .track_style(move |s| {
            s.w(px(52.))
                .h(px(32.))
                .rounded_full()
                .p_1()
                .bg(move || {
                    if read() {
                        primary()
                    } else {
                        surface_container_high()
                    }
                })
                .border_1()
                .border_color(move || if read() { primary() } else { outline() })
        })
        .thumb_style(move |s| {
            s.size(px(22.))
                .rounded_full()
                .bg(move || if read() { on_primary() } else { outline() })
                .translate_x(move || px(if read() { 20. } else { 0. }))
                .style_when(
                    || !reduce_motion(),
                    |s| s.transition_transform().ease_spring(spatial()),
                )
        })
        .on_change(move |on: &bool| change(*on))
        .child(text(label).flex_1())
        .into_element()
}
