use super::*;
use lava_core::{
    markdown::{CalloutFold, CalloutKind},
    theme::{MonetSeedPreset, harmonize_callout_accent},
};

pub(super) fn card(
    cx: RenderContext,
    node: &CustomNode,
    kind: CalloutKind,
    fold: CalloutFold,
    at: usize,
) -> AnyElement {
    let card = element_ref();
    let accent = move || {
        let seed = cx
            .theme
            .active_seed_color()
            .map(to_rgb)
            .unwrap_or(MonetSeedPreset::LavaTerracotta.color());
        let color = m3_color_from_rgb(harmonize_callout_accent(kind.base_color(), seed));
        AdaptiveColor::new(color, nsh_core::Hsla::from(color).lighten(0.58))
    };
    use CalloutKind::*;
    let icon = match kind {
        Note => LavaIcon::Note,
        Info => LavaIcon::Info,
        Tip => LavaIcon::Tip,
        Important => LavaIcon::Star,
        Warning | Caution | Attention => LavaIcon::Warning,
        Danger => LavaIcon::Danger,
        Question => LavaIcon::Question,
        Cite | Quote => LavaIcon::Quote,
        Summary => LavaIcon::Summary,
    };
    let open =
        move || fold == CalloutFold::None || cx.ws.expanded(at, fold == CalloutFold::Expanded);
    let title = view()
        .flex_row()
        .items_center()
        .flex_1()
        .gap_2()
        .text_color(accent)
        .child(lava_icon(icon, 20.))
        .child(
            text(node.text.clone())
                .font_weight(FontWeight::MEDIUM)
                .flex_1(),
        );
    let header = if fold == CalloutFold::None {
        view()
            .flex_row()
            .items_center()
            .px_3()
            .py_2()
            .child(title)
            .into_element()
    } else {
        row_button(node.text.clone())
            .expanded(move || Some(open()))
            .px_3()
            .child(title)
            .on_press(move || {
                if !reduce_motion() {
                    card.animate_layout(nsh_core::element::LayoutTransition::spring(spatial()));
                }
                cx.ws.toggle_callout(at)
            })
            .child(
                lava_icon(LavaIcon::Next, 20.)
                    .text_color(accent)
                    .rotate(move || deg(if open() { 90. } else { 0. }))
                    .style_when(
                        || !reduce_motion(),
                        |s| s.transition_transform().ease_spring(spatial()),
                    ),
            )
            .into_element()
    };
    let body = node.children.clone();
    view()
        .element_ref(&card)
        .rounded_xl()
        .bg(move || accent().opacity(0.09))
        .border_1()
        .border_color(move || accent().opacity(0.24))
        .child(header)
        .child(when(open, move || {
            view().px_3().pb_3().child(cx.nested(body.clone()))
        }))
        .into_element()
}
