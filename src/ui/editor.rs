use super::{
    controls::*,
    icons::{LavaIcon, lava_icon},
    theme::*,
};
use crate::store::FontStore;
use lava_core::syntax::{SyntaxEngine, SyntaxThemeProvider};
use nsh_base::{editor::*, text_view::PartStyle};
use nsh_core::{element::StyleRefinement, prelude::*};

// NSH 0.11.1 consumes IME events in the editor's nested input. Track
// the lifetime of its marked span as well as the host event. The menu
// likewise has no close event (e.g. when filtering leaves no results).
fn mounted_part(flag: Signal<bool>) -> PartStyle {
    PartStyle(
        StyleRefinement::default()
            .style_with(move |style| {
                // Style bindings run in an effect. Publish both lifecycle changes
                // after rendering, in order, even if the part remounts this commit.
                let publish = move |mounted| {
                    nsh_core::element::after_render(move || {
                        flag.try_set(mounted);
                    });
                };
                publish(true);
                cleanup(move || publish(false));
                style
            })
            .into(),
    )
}

pub fn styles(id: &str, marked: Signal<bool>, popup: Signal<bool>) -> EditorStyles {
    let engine = SyntaxEngine::shared();
    let mut styles = EditorStyles::default();
    let part = |s: StyleRefinement| Some(PartStyle(s.into()));
    let bg = |v| StyleRefinement::default().bg(m3_color_from_rgb(v));
    let fg = |v| StyleRefinement::default().text_color(m3_color_from_rgb(v));
    styles.composition = Some(mounted_part(marked));
    styles.completion_menu = Some(mounted_part(popup));
    let Some(theme) = engine
        .resolve(id)
        .or_else(|| engine.resolve("catppuccin-latte"))
    else {
        return styles;
    };
    let c = theme.chrome;
    styles.content = part(bg(c.base).text_color(m3_color_from_rgb(c.text)));
    styles.line = part(fg(c.text));
    styles.gutter = part(bg(c.mantle));
    styles.active_line = part(bg(c.active_line));
    styles.selection = part(bg(c.selection));
    styles.line_number = part(fg(c.line_number));
    styles.active_line_number = part(fg(c.text));
    styles.fold_marker = part(fg(c.line_number));
    styles.caret = part(bg(c.cursor));
    styles.search_match = part(StyleRefinement::default().bg(tertiary_container()));
    styles.current_search_match = part(
        StyleRefinement::default()
            .bg(primary_container())
            .border(px(1.5))
            .border_color(primary()),
    );
    styles
}

pub fn banner(fonts: FontStore) -> AnyElement {
    when(
        move || fonts.show_banner(),
        move || {
            view()
                .flex_row()
                .items_center()
                .px_2()
                .gap_2()
                .bg(surface_container_low)
                .text_color(on_surface_variant)
                .child(lava_icon(LavaIcon::Info, 18.))
                .child(view().flex_1().child(when(
                    move || fonts.progress().is_some(),
                    move || text(move || fonts.progress().unwrap_or_default()).text_sm(),
                )))
                .child(
                    row_button("下载 Maple Mono NF CN")
                        .px_2()
                        .text_color(primary)
                        .disabled(move || fonts.downloading())
                        .on_press(move || fonts.download_maple_mono(nsh_core::cache_dir()))
                        .child(
                            text(move || {
                                if fonts.downloading() {
                                    "安装中…"
                                } else {
                                    "下载 Maple Mono NF CN"
                                }
                            })
                            .text_sm(),
                        ),
                )
                .child(icon_action(
                    "关闭字体提示",
                    LavaIcon::Close,
                    move || fonts.dismiss(),
                ))
        },
    )
    .into_element()
}

#[derive(Clone, Copy)]
pub enum Action {
    Media,
    Run(EditorCommand),
    Wrap(&'static str, &'static str),
}
pub fn toolbar(perform: impl Fn(Action) + 'static + Copy) -> AnyElement {
    use Action::*;
    use LavaIcon::*;
    scroll()
        .horizontal()
        .test_id("markdown-toolbar")
        .h(px(48.))
        .flex_shrink_0()
        .bg(surface_container)
        .text_color(on_surface)
        .child(
            view().flex_row().children(
                [
                    ("撤销", Undo, Run(EditorCommand::Undo)),
                    ("重做", Redo, Run(EditorCommand::Redo)),
                    ("标题", Heading, Wrap("# ", "")),
                    ("加粗", Bold, Wrap("**", "**")),
                    ("行内代码", Code, Wrap("`", "`")),
                    ("链接", Backlinks, Wrap("[", "]()")),
                    ("任务列表", Off, Wrap("- [ ] ", "")),
                    ("引用", Quote, Wrap("> ", "")),
                    ("公式", Formula, Wrap("$", "$")),
                    ("媒体链接", Attach, Media),
                    ("缩进", Indent, Run(EditorCommand::Indent)),
                ]
                .map(|(name, icon, action)| {
                    icon_action(name, icon, move || perform(action))
                        .size(px(48.))
                        .flex_shrink_0()
                }),
            ),
        )
        .into_element()
}

#[derive(Clone, Copy)]
pub struct FindBar {
    handle: ComponentRef<Editor>,
    open: Signal<bool>,
    replace: Signal<bool>,
    query: Signal<SharedString>,
    replacement: Signal<SharedString>,
    case: Signal<bool>,
    regex: Signal<bool>,
    pub result: Signal<EditorSearchResult>,
}
impl FindBar {
    pub fn new(handle: ComponentRef<Editor>) -> Self {
        let bar = Self {
            handle,
            open: signal(false),
            replace: signal(false),
            query: signal(SharedString::default()),
            replacement: signal(SharedString::default()),
            case: signal(false),
            regex: signal(false),
            result: signal(Default::default()),
        };
        for (key, replace) in [("mod+f", false), ("mod+h", true)] {
            shortcut(key, move || bar.show(replace))
        }
        bar
    }
    pub(crate) fn show(self, replace: bool) {
        self.replace.set(replace);
        self.open.set(true)
    }
    pub fn search(self) -> Option<EditorSearch> {
        if !self.open.get() {
            return None;
        }
        let mut s = EditorSearch::new(self.query.get());
        s.case_sensitive = self.case.get();
        s.regex = self.regex.get();
        Some(s)
    }
    fn run(self, cmd: EditorCommand) {
        if let Some(api) = self.handle.api::<EditorApi>() {
            api.run(cmd)
        }
    }
    fn close(self) {
        self.open.set(false);
        if let Some(api) = self.handle.api::<EditorApi>() {
            api.focus()
        }
    }
    fn replace(self, all: bool) {
        if let Some(api) = self.handle.api::<EditorApi>() {
            let text = self.replacement.get().to_string();
            if all {
                api.replace_all(text);
            } else {
                api.replace(text)
            }
        }
    }
    pub fn view(self) -> AnyElement {
        when(self.open, move || {
            shortcut("escape", move || self.close());
            view()
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .max_w_full()
                .rounded_xl()
                .shadow_md()
                .bg(surface_container_high)
                .text_color(on_surface)
                .p_1()
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .flex_wrap()
                        .child(
                            nsh_base::input()
                                .test_id("find-input")
                                .label("查找")
                                .placeholder("查找")
                                .auto_focus(true)
                                .value(move || self.query.get().to_string())
                                .on_change(move |s: &str| self.query.set(s.to_owned().into()))
                                .on_submit(move |_: &str| self.run(EditorCommand::FindNext))
                                .w(px(136.))
                                .min_w(px(48.))
                                .min_h(target_size)
                                .px_2()
                                .bg(surface)
                                .rounded_lg()
                                .border_1()
                                .border_color(outline_variant)
                                .focus(|s| s.border_color(primary)),
                        )
                        .child(
                            text(move || {
                                let r = self.result.get();
                                if r.error.is_some() {
                                    "正则有误".to_owned()
                                } else {
                                    format!("{} / {}", r.current.map_or(0, |i| i + 1), r.count)
                                }
                            })
                            .test_id("match-count")
                            .tabular_nums()
                            .text_sm(),
                        )
                        .children(
                            [
                                ("区分大小写", "Aa", self.case),
                                ("正则表达式", ".*", self.regex),
                            ]
                            .map(|(name, label, active)| {
                                row_button(name)
                                    .selected(active)
                                    .justify_center()
                                    .style_when(active, |s| {
                                        s.bg(primary_container).text_color(on_primary_container)
                                    })
                                    .on_press(move || active.update(|v| *v = !*v))
                                    .child(text(label))
                            }),
                        )
                        .child(icon_action("上一处", LavaIcon::Back, move || {
                            self.run(EditorCommand::FindPrevious)
                        }))
                        .child(icon_action("下一处", LavaIcon::Forward, move || {
                            self.run(EditorCommand::FindNext)
                        }))
                        .child(icon_action("关闭查找", LavaIcon::Close, move || {
                            self.close()
                        })),
                )
                .child(when(self.replace, move || {
                    view()
                        .flex_row()
                        .gap_1()
                        .items_center()
                        .child(
                            nsh_base::input()
                                .test_id("replace-input")
                                .label("替换为")
                                .placeholder("替换为")
                                .flex_1()
                                .min_h(target_size)
                                .px_2()
                                .bg(surface)
                                .rounded_lg()
                                .border_1()
                                .border_color(outline_variant)
                                .focus(|s| s.border_color(primary))
                                .value(move || self.replacement.get().to_string())
                                .on_change(move |s: &str| self.replacement.set(s.to_owned().into()))
                                .on_submit(move |_: &str| self.replace(false)),
                        )
                        .children([("替换", false), ("全部替换", true)].map(|(name, all)| {
                            row_button(name)
                                .px_2()
                                .text_color(primary)
                                .on_press(move || self.replace(all))
                                .child(text(name).text_sm())
                        }))
                }))
        })
        .into_element()
    }
}
