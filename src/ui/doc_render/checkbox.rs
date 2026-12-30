use super::*;
use md::{CheckboxNode, CheckboxState};

fn state_icon(state: CheckboxState) -> (LavaIcon, &'static str) {
    use CheckboxState::*;
    match state {
        Unchecked => (LavaIcon::Off, "未完成"),
        Checked => (LavaIcon::Done, "已完成"),
        InProgress => (LavaIcon::Progress, "进行中"),
        Cancelled => (LavaIcon::Cancel, "已取消"),
        Forwarded => (LavaIcon::Forward, "已转交"),
        Scheduled => (LavaIcon::Schedule, "已安排"),
        Important => (LavaIcon::Alert, "重要"),
        Question => (LavaIcon::Question, "待确认"),
        Starred => (LavaIcon::Star, "已加星"),
        Note => (LavaIcon::Note, "笔记"),
        Info => (LavaIcon::Info, "信息"),
    }
}
pub(super) fn task(cx: RenderContext, node: &CustomNode, task: CheckboxNode) -> AnyElement {
    let (icon, label) = state_icon(task.state);
    let at = task.bracket_byte_offset;
    let picker = signal(false);
    let primary_press = move || cx.ws.toggle_checkbox(at, task.state.next_primary_toggle());
    let button = icon_action(format!("任务 · {label}"), icon, primary_press)
        .test_id(&format!("task-{at}"))
        .selected(task.state == CheckboxState::Checked)
        .text_color(move || match task.state {
            CheckboxState::Cancelled | CheckboxState::Unchecked => on_surface_variant(),
            CheckboxState::Important => error(),
            _ => primary(),
        });
    let options = nsh_base::popover()
        .open(move || Some(picker.get()))
        .on_open_change(move |e: &nsh_base::PopoverEvent| {
            if let nsh_base::PopoverEvent::OpenChange(value, _) = e {
                picker.set(*value)
            }
        })
        .trigger(
            row_button("切换任务状态")
                .justify_center()
                .child(lava_icon(LavaIcon::More, 18.)),
        )
        .child(
            view()
                .rounded_xl()
                .p_2()
                .bg(surface_container_high)
                .text_color(on_surface)
                .w(px(256.))
                .flex_row()
                .flex_wrap()
                .children(CheckboxState::ALL.into_iter().map(move |s| {
                    let (icon, name) = state_icon(s);
                    row_button(name)
                        .px_2()
                        .w(px(120.))
                        .selected(s == task.state)
                        .on_press(move || {
                            picker.set(false);
                            cx.ws.toggle_checkbox(at, s);
                        })
                        .child(lava_icon(icon, 18.))
                        .child(text(name).text_sm())
                })),
        );
    view()
        .flex_row()
        .items_start()
        .child(
            view()
                .on_context_menu(move |_: &ContextMenuEvent| picker.set(true))
                .on_long_press(move |_: &PressEvent| picker.set(true))
                .child(button),
        )
        .child(
            view()
                .flex_1()
                .pt_1()
                .child(cx.nested(node.children.clone())),
        )
        .child(options)
        .into_element()
}
