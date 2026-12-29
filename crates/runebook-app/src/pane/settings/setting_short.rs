use super::*;

pub(super) fn short_setting(
    id: &'static str,
    label: &'static str,
    sentence: &'static str,
    tip: &'static str,
    muted: impl Into<gpui_kit::Hsla>,
    control: impl IntoElement,
) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(label_block(id, label, sentence, tip, muted)),
        )
        .child(div().flex_shrink_0().child(control))
}

pub(in super::super) fn stacked_setting(
    id: &'static str,
    label: &'static str,
    sentence: &'static str,
    tip: &'static str,
    muted: impl Into<gpui_kit::Hsla>,
    control: impl IntoElement,
) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(label_block(id, label, sentence, tip, muted))
        .child(control)
}

pub(super) fn toggle_row(
    copy: SwitchCopy,
    on: bool,
    muted: impl Into<gpui_kit::Hsla>,
    on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    short_setting(
        copy.label_id,
        copy.label,
        copy.sentence,
        copy.tip,
        muted,
        Switch::new(copy.id)
            .checked(on)
            .cursor_pointer()
            .accessibility_label(copy.label)
            .tooltip(copy.tip)
            .on_change(on_change),
    )
}

pub(super) fn label_block(
    id: &'static str,
    label: &'static str,
    sentence: &'static str,
    tip: &'static str,
    muted: impl Into<gpui_kit::Hsla>,
) -> impl IntoElement {
    let muted = muted.into();
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_1()
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(div().text_sm().child(label))
        .child(div().text_sm().text_color(muted).child(sentence))
}

pub(super) fn text_setting(state: &Entity<InputState>) -> impl IntoElement {
    Input::new(state).w_full()
}

pub(super) fn secret_setting(state: &Entity<InputState>) -> impl IntoElement {
    Input::new(state)
        .w_full()
        .content_type(InputContentType::Password)
        .mask_toggle()
}
