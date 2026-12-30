use super::search::Navigation;
use crate::{
    store::VaultStore,
    ui::{controls::*, theme::*},
};
use lava_core::index::SearchQuery;
use nsh_core::prelude::*;
use nsh_m3::theme::TypographyToken;

pub fn panel(vault: VaultStore, nav: Navigation) -> AnyElement {
    let links = vault.search().backlinks;
    view()
        .flex_1()
        .test_id("backlinks-panel")
        .bg(surface_container_low)
        .p_3()
        .gap_2()
        .child(nav.header(move || format!("反向链接 ({})", links.with(Vec::len))))
        .child(when(
            move || links.with(Vec::is_empty),
            || text("当前笔记暂无反向链接").text_color(on_surface_variant),
        ))
        .child(
            list(
                move || links.with(Vec::len),
                move |cell| {
                    dynamic(move || {
                        let h = links.with(|v| v.get(cell.index()).cloned())?;
                        let path = h.source_path;
                        let label = h.link_label;
                        let q = SearchQuery {
                            pattern: label.clone(),
                            case_sensitive: true,
                            ..Default::default()
                        };
                        Some(
                            row_button(format!("{} 第 {} 行", h.source_title, h.line))
                                .test_id(&format!("backlink-{}", cell.index()))
                                .flex_col()
                                .items_start()
                                .p_3()
                                .mb_2()
                                .bg(surface)
                                .child(
                                    typography(h.source_title, TypographyToken::TitleSmall)
                                        .truncate(),
                                )
                                .child(
                                    text(path.as_str().to_owned())
                                        .text_xs()
                                        .text_color(on_surface_variant)
                                        .truncate(),
                                )
                                .child(
                                    text(format!("第 {} 行", h.line))
                                        .text_xs()
                                        .text_color(on_surface_variant),
                                )
                                .child(
                                    text("")
                                        .text_sm()
                                        .child(text(h.snippet_before))
                                        .child(text(label).text_color(primary))
                                        .child(text(h.snippet_after)),
                                )
                                .on_press(move || {
                                    nav.reveal(
                                        vault,
                                        path.clone(),
                                        h.byte_range.start,
                                        q.clone(),
                                        None,
                                    );
                                }),
                        )
                    })
                },
            )
            .estimated_item_size(px(148.))
            .flex_1(),
        )
        .into_element()
}
