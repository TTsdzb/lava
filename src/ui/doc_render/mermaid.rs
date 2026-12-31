use super::*;
use lava_core::mermaid::{DiagramRenderer, DiagramTheme, MermaidRsRenderer, svg_data_uri};

pub(super) fn card(cx: RenderContext, source: String) -> AnyElement {
    let result = signal(None);
    let show = signal(false);
    let code = source.clone();
    let generation: Stored<u64> = stored(0);
    effect(move || {
        let job = generation.with(|g| {
            *g += 1;
            *g
        });
        let palette = nsh_m3::theme::theme();
        let scheme = if dark() {
            &palette.dark
        } else {
            &palette.light
        };
        let theme = DiagramTheme {
            is_dark: dark(),
            bg: to_rgb(scheme.surface),
            surface: to_rgb(scheme.surface_container),
            primary: to_rgb(scheme.primary),
            text: to_rgb(scheme.on_surface),
            border: to_rgb(scheme.outline_variant),
            font_family: "Noto Sans CJK SC".into(),
        };
        let cache = nsh_core::cache_dir();
        let source = source.clone();
        spawn(async move {
            let svg = blocking(move || match cache {
                Some(dir) => MermaidRsRenderer.render_cached(&dir.join("mermaid"), &source, &theme),
                None => MermaidRsRenderer.render_svg(&source, &theme),
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|v| v.map_err(|e| e.to_string()));
            if generation.try_with(|g| *g) == Some(job) {
                result.try_set(Some(svg));
            }
        });
    });
    view()
        .border_1()
        .border_color(outline_variant)
        .rounded_xl()
        .p_3()
        .child(dynamic(move || match result.get() {
            Some(Ok(svg_text)) => {
                let uri = svg_data_uri(&svg_text);
                let img = LightboxState {
                    src: uri.clone(),
                    alt: "Mermaid 图表".into(),
                    file_size_bytes: Some(svg_text.len() as u64),
                    format_label: "SVG".into(),
                    zoom: 1.,
                    index: 0,
                    total: 1,
                };
                row_button("放大图表")
                    .justify_center()
                    .on_press(move || cx.ws.show_gallery(vec![img.clone()], 0))
                    .child(media_cards::vector(uri, signal(1.)).w_full().h(px(220.)))
                    .into_element()
            }
            Some(Err(e)) => {
                let code = code.clone();
                view()
                    .gap_2()
                    .child(text(e).text_color(error))
                    .child(
                        row_button("查看源码")
                            .on_press(move || show.update(|v| *v = !*v))
                            .child(text(move || {
                                if show.get() {
                                    "收起源码"
                                } else {
                                    "查看源码"
                                }
                            })),
                    )
                    .child(when(show, move || {
                        text(code.clone()).font_family("monospace")
                    }))
                    .into_element()
            }
            None => text("正在绘制图表…")
                .text_color(on_surface_variant)
                .into_element(),
        }))
        .into_element()
}
