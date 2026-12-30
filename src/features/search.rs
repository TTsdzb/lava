use crate::{
    store::{VaultStore, WorkspaceMode},
    ui::{controls::*, icons::LavaIcon, theme::*},
};
use lava_core::{
    index::{NoteSearchGroup, SearchQuery},
    links::VaultPath,
};
use nsh_core::prelude::*;
use nsh_m3::theme::TypographyToken;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Files,
    Search,
    Backlinks,
}

#[derive(Clone, Copy)]
pub struct Navigation {
    pub panel: Signal<Panel>,
    vault: VaultStore,
    pub drawer: Signal<bool>,
    pub sidebar: Signal<bool>,
    pub settings: Signal<Option<super::settings::Page>>,
}
impl Navigation {
    pub fn new(vault: VaultStore) -> Self {
        let restored = vault.workspace().backlinks_open();
        Self {
            vault,
            drawer: signal(false),
            panel: signal(if restored {
                Panel::Backlinks
            } else {
                Panel::Files
            }),
            sidebar: signal(true),
            settings: signal(None),
        }
    }

    pub fn close(self) {
        self.panel.set(Panel::Files);
        self.vault.workspace().set_backlinks_open(false);
    }

    pub fn open(self, panel: Panel) {
        if self.panel.get() == panel && WindowClass::current().wide() {
            if panel == Panel::Backlinks {
                self.close();
            } else {
                self.sidebar.update(|v| *v = !*v);
            }
        } else {
            if panel != Panel::Backlinks {
                self.sidebar.set(true);
            }
            self.panel.set(panel);
            self.vault
                .workspace()
                .set_backlinks_open(panel == Panel::Backlinks);
        }
    }
    pub fn mobile(self, vault: VaultStore) -> AnyElement {
        dynamic(move || {
            let class = WindowClass::current();
            let body = match self.panel.get() {
                Panel::Search if !class.wide() => panel(vault, self),
                Panel::Backlinks if class == WindowClass::Compact => {
                    super::backlinks::panel(vault, self)
                }
                Panel::Backlinks if class != WindowClass::Large => {
                    return Some(
                        nsh_base::sheet()
                            .side(Placement::Right)
                            .open(Some(true))
                            .grabber(false)
                            .accessibility_label("反向链接")
                            .on_open_change(move |event: &nsh_base::SheetEvent| {
                                if let nsh_base::SheetEvent::OpenChange(false, _) = event {
                                    self.close();
                                }
                            })
                            .popup_style(|s| s.bg(surface_container_low).w(px(320.)).h_full())
                            .backdrop_style(|s| s.bg(|| scrim().opacity(0.35)))
                            .child(
                                view()
                                    .p_safe_area()
                                    .flex_1()
                                    .child(super::backlinks::panel(vault, self)),
                            )
                            .into_element(),
                    );
                }
                _ => return None,
            };
            Some(workspace_modal(
                "mobile-panel",
                "知识库导航",
                move || self.close(),
                body,
            ))
        })
    }
    pub fn header(self, title: impl IntoReactive<SharedString>) -> AnyElement {
        view()
            .flex_row()
            .items_center()
            .child(typography(title, TypographyToken::TitleMedium).flex_1())
            .child(when(
                || !WindowClass::current().wide(),
                move || {
                    icon_action("打开设置", LavaIcon::Settings, move || {
                        super::settings::open(self)
                    })
                },
            ))
            .child(icon_action("关闭侧栏", LavaIcon::Close, move || {
                self.drawer.set(false);
                self.close()
            }))
            .into_element()
    }
    pub fn reveal(
        self,
        vault: VaultStore,
        path: VaultPath,
        at: usize,
        query: SearchQuery,
        nth: Option<usize>,
    ) {
        let ws = vault.workspace();
        ws.open_note(path.clone());
        if ws.active_tab() != Some(path.clone()) {
            return;
        }
        if !WindowClass::current().wide()
            || (WindowClass::current() == WindowClass::Expanded
                && self.panel.get() == Panel::Backlinks)
        {
            self.close();
            self.drawer.set(false);
        }
        let search = vault.search();
        let nth = nth.unwrap_or_else(|| {
            ws.current()
                .and_then(|t| {
                    t.buffer_source
                        .get(..at)
                        .map(|s| s.matches(&query.pattern).count())
                })
                .unwrap_or_default()
        });
        search.active_match.set(nth);
        if ws.mode() == WorkspaceMode::Reading {
            search.show_find(query, nth);
        } else {
            request_animation_frame(move |_| ws.reveal_byte(&path, at));
        }
    }
}

pub fn panel(vault: VaultStore, nav: Navigation) -> AnyElement {
    let s = vault.search();
    let toggle = |id: &str, label: &'static str, name: &'static str, value: Signal<bool>| {
        choice_button(name, move || value.get())
            .test_id(id)
            .on_press(move || value.update(|x| *x = !*x))
            .child(text(label))
    };
    let results = list(
        move || s.results.with(|r| r.as_ref().map_or(0, |r| r.groups.len())),
        move |cell| {
            dynamic(move || {
                s.results
                    .with(|r| r.as_ref()?.groups.get(cell.index()).cloned())
                    .map(|g| group(vault, nav, g))
            })
        },
    )
    .keys(move || {
        s.results.with(|r| {
            r.iter()
                .flat_map(|r| r.groups.iter().map(|g| g.path.clone()))
                .collect::<Vec<_>>()
        })
    })
    .estimated_item_size(px(140.))
    .flex_1();
    view()
        .test_id("search-panel")
        .flex_1()
        .p_3()
        .gap_2()
        .bg(surface_container_low)
        .child(nav.header("全文搜索"))
        .child(
            view()
                .flex_row()
                .gap_1()
                .items_center()
                .child(
                    field("global-search-input", "搜索笔记", s.query)
                        .auto_focus(true)
                        .flex_1()
                        .min_w(px(0.)),
                )
                .child(toggle(
                    "search-case-toggle",
                    "Aa",
                    "区分大小写",
                    s.case_sensitive,
                ))
                .child(toggle(
                    "search-regex-toggle",
                    ".*",
                    "正则表达式",
                    s.use_regex,
                )),
        )
        .child(field("search-dir-filter", "目录范围", s.dir_filter))
        .child(when(
            move || s.regex_error.with(Option::is_some),
            move || {
                text(move || s.regex_error.get().unwrap_or_default())
                    .text_color(error)
                    .text_sm()
            },
        ))
        .child(
            text(move || {
                if s.indexing.get() {
                    return "正在建立索引…".into();
                }
                if s.searching.get() {
                    return "搜索中…".into();
                }
                s.results.with(|r| {
                    r.as_ref().map_or_else(String::new, |r| {
                        format!("{} 篇笔记 · {} 处匹配", r.total_notes, r.total_matches)
                    })
                })
            })
            .text_sm()
            .text_color(on_surface_variant),
        )
        .child(results)
        .into_element()
}
fn group(vault: VaultStore, nav: Navigation, g: NoteSearchGroup) -> AnyElement {
    view()
        .gap_1()
        .py_2()
        .child(
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .child(
                    typography(g.title, TypographyToken::TitleSmall)
                        .flex_1()
                        .truncate(),
                )
                .child(
                    text(g.hits.len().to_string())
                        .text_sm()
                        .px_2()
                        .rounded_full()
                        .bg(secondary_container)
                        .text_color(on_secondary_container),
                ),
        )
        .child(
            text(g.parent_dir.as_str().to_owned())
                .text_xs()
                .text_color(on_surface_variant)
                .truncate(),
        )
        .children(g.hits.into_iter().enumerate().map(|(nth, hit)| {
            let path = g.path.clone();
            let span = hit.snippet_match_range;
            let snippet = hit.snippet;
            row_button(format!("{} 第 {} 行", path.as_str(), hit.line))
                .test_id(&format!("search-hit-{}-{nth}", path.as_str()))
                .py_2()
                .px_1()
                .on_press(move || {
                    if let Ok(q) = vault.search().search_query() {
                        nav.reveal(vault, path.clone(), hit.byte_range.start, q, Some(nth))
                    }
                })
                .child(
                    text("")
                        .flex_1()
                        .text_sm()
                        .child(text(snippet[..span.start].to_owned()))
                        .child(
                            text(snippet[span.clone()].to_owned())
                                .bg(tertiary_container)
                                .text_color(on_tertiary_container),
                        )
                        .child(text(snippet[span.end..].to_owned())),
                )
        }))
        .into_element()
}
pub fn find_bar(vault: VaultStore) -> AnyElement {
    let s = vault.search();
    let count = move || s.reading_find_matches.with(Vec::len);
    let step = move |forward: bool| {
        let len = count();
        if len > 0 {
            s.reading_find_current
                .update(|i| *i = (*i + if forward { 1 } else { len - 1 }) % len)
        }
    };
    when(
        move || s.reading_find_open.get() && vault.workspace().mode() == WorkspaceMode::Reading,
        move || {
            shortcut("escape", move || s.close_find());
            view()
                .flex_row()
                .items_center()
                .px_2()
                .gap_1()
                .bg(surface_container)
                .child(
                    field("reading-find-input", "页内查找", s.reading_find_query)
                        .flex_1()
                        .min_w(px(0.))
                        .auto_focus(true)
                        .on_change(move |v: &str| {
                            s.show_find(
                                SearchQuery {
                                    pattern: v.into(),
                                    ..Default::default()
                                },
                                0,
                            )
                        })
                        .on_submit(move |_: &str| step(true)),
                )
                .child(
                    text(move || {
                        format!(
                            "{} / {}",
                            (s.reading_find_current.get() + 1).min(count()),
                            count()
                        )
                    })
                    .text_sm(),
                )
                .child(icon_action("上一处", LavaIcon::Back, move || {
                    step(false)
                }))
                .child(icon_action("下一处", LavaIcon::Forward, move || {
                    step(true)
                }))
                .child(icon_action(
                    "关闭页内查找",
                    LavaIcon::Close,
                    move || s.close_find(),
                ))
        },
    )
    .into_element()
}
