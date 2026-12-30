use super::*;

pub(super) fn pill(cx: RenderContext, at: usize, content: Vec<Inline>) -> AnyElement {
    let hover = signal(false);
    let visible = move || cx.ws.revealed(at) || hover.get();
    row_button("点击显示黑幕内容")
        .accessibility_label(move || {
            Some(SharedString::from(if visible() {
                "隐藏黑幕内容"
            } else {
                "点击显示黑幕内容"
            }))
        })
        .test_id(&format!("spoiler-{at}"))
        .px_3()
        .rounded_full()
        .bg(move || {
            if visible() {
                surface_container_high()
            } else {
                inverse_surface()
            }
        })
        .border_1()
        .border_color(move || {
            if visible() {
                outline()
            } else {
                inverse_surface()
            }
        })
        .on_mouse_enter(move |_: &MouseEvent| {
            if WindowClass::current().wide() {
                hover.set(true)
            }
        })
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
        .on_press(move || {
            hover.set(false);
            cx.ws.toggle_spoiler(at);
        })
        .child(
            when(visible, move || {
                cx.nested(vec![Block::paragraph(content.clone())])
            })
            .otherwise(|| {
                text("点击显示黑幕内容")
                    .text_sm()
                    .text_color(inverse_on_surface)
            }),
        )
        .into_element()
}
