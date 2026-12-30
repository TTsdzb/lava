use super::*;
use crate::platform;
use lava_core::syntax::{HighlightedCode, SyntaxEngine};
use std::time::Duration;

pub(super) fn card(cx: RenderContext, block: &CodeBlock) -> AnyElement {
    let code = block.code.clone();
    let language = block.language.clone();
    let copied = signal(false);
    let highlighted = signal(None);
    let copy = code.clone();
    let searchable = code.clone();
    let generation: Stored<u64> = stored(0);
    effect(move || {
        let job = generation.with(|g| {
            *g += 1;
            *g
        });
        let config = cx.vault.vault_config().theme;
        let id = if dark() {
            config.syntax_dark
        } else {
            config.syntax_light
        };
        let code = code.clone();
        let lang = language.clone();
        spawn(async move {
            if let Ok(h) =
                blocking(move || SyntaxEngine::shared().highlight_code(lang.as_deref(), &code, &id))
                    .await
                && generation.try_with(|g| *g) == Some(job)
            {
                highlighted.try_set(Some(Rc::new(h)));
            }
        });
    });
    let label = block.language.clone().unwrap_or_else(|| "纯文本".into());

    view()
        .border_1()
        .border_color(outline_variant)
        .rounded_xl()
        .overflow_hidden()
        .child(dynamic(move || {
            let Some(h) = highlighted.get() else {
                return text("正在加载代码…")
                    .p_3()
                    .text_color(on_surface_variant)
                    .into_element();
            };
            let chrome = h.chrome;
            let copy = copy.clone();
            view()
                .bg(m3_color_from_rgb(chrome.base))
                .text_color(m3_color_from_rgb(chrome.text))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .pl_3()
                        .bg(m3_color_from_rgb(chrome.mantle))
                        .border_b_1()
                        .border_color(m3_color_from_rgb(chrome.crust))
                        .child(text(label.clone()).text_sm().flex_1())
                        .child(
                            row_button("复制代码")
                                .px_3()
                                .on_press(move || {
                                    let copy = copy.clone();
                                    spawn(async move {
                                        if platform::copy_to_clipboard(copy).await {
                                            copied.try_set(true);
                                            set_timeout(Duration::from_secs(2), move || {
                                                copied.try_set(false);
                                            });
                                        } else {
                                            cx.ws.toast("无法复制代码。")
                                        }
                                    });
                                })
                                .child(dynamic(move || {
                                    lava_icon(
                                        if copied.get() {
                                            LavaIcon::Check
                                        } else {
                                            LavaIcon::Copy
                                        },
                                        16.,
                                    )
                                }))
                                .child(
                                    text(move || if copied.get() { "已复制" } else { "复制" })
                                        .text_sm(),
                                ),
                        ),
                )
                .child(lines(&h, cx.vault, &searchable))
                .into_element()
        }))
        .into_element()
}

fn lines(h: &HighlightedCode, vault: VaultStore, code: &str) -> AnyElement {
    // Custom code cards own their text spans. TextView accounts for their
    // length in plain_text, but only decorates its native inline children.
    let matches = lava_core::index::find_matches_in_text(code, &vault.search().reading_query())
        .unwrap_or_default();
    let index = lava_core::text_coords::Utf16LineIndex::new(code);
    let fonts = use_context::<crate::store::FontStore>();
    scroll()
        .horizontal()
        .child(
            view()
                .py_2()
                .font_family(move || {
                    let family = vault.vault_config().typography.editor_font_family;
                    match fonts {
                        Some(fonts) => fonts.family(family),
                        None => family.into(),
                    }
                })
                .text_sm()
                .children(h.lines.iter().enumerate().map(|(i, line)| {
                    view()
                        .flex_row()
                        .pr_4()
                        .min_h(px(22.))
                        .child(
                            text((i + 1).to_string())
                                .w(px(44.))
                                .pr_3()
                                .tabular_nums()
                                .text_right()
                                .text_color(m3_color_from_rgb(h.chrome.line_number)),
                        )
                        .child(text("").whitespace_nowrap().children(code_line(
                            line,
                            index.line_start_utf8(i).unwrap_or(code.len()),
                            &matches,
                            h.chrome.selection,
                        )))
                })),
        )
        .into_element()
}

fn code_line(
    line: &[lava_core::syntax::HighlightedSpan],
    mut start: usize,
    matches: &[std::ops::Range<usize>],
    selection: lava_core::theme::RgbColor,
) -> Vec<Text> {
    let mut pieces = Vec::new();
    for token in line {
        let end = start + token.text.len();
        let mut cursor = start;
        let mut push = |a: usize, b: usize, marked: bool| {
            if a >= b {
                return;
            }
            let chunk = &token.text[a - start..b - start];
            pieces.push(
                text(chunk.to_owned())
                    .text_color(m3_color_from_rgb(token.fg))
                    .when(token.bold, |t| t.font_weight(FontWeight::BOLD))
                    .when(token.italic, |t| t.italic())
                    .when(token.underline, |t| t.underline())
                    .when(marked, |t| t.bg(m3_color_from_rgb(selection))),
            );
        };
        for span in matches[matches.partition_point(|m| m.end <= start)..]
            .iter()
            .take_while(|m| m.start < end)
        {
            push(cursor, span.start, false);
            push(span.start.max(cursor), span.end.min(end), true);
            cursor = span.end.min(end);
        }
        push(cursor, end, false);
        start = end;
    }
    pieces
}
