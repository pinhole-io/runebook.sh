use super::*;

pub(super) fn held_rows(panel: &Panel, view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    let cards: Vec<AnyElement> = panel
        .held
        .iter()
        .enumerate()
        .map(|(index, row)| held_card(index, &row.label, muted, view.clone()).into_any_element())
        .collect();
    div()
        .flex_shrink_0()
        .border_t_1()
        .border_color(border)
        .px_2()
        .py_2()
        .flex()
        .flex_col()
        .gap_2()
        .children(cards)
}

pub(super) fn held_card(
    index: usize,
    label: &str,
    muted: Hsla,
    view: WeakEntity<Root>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_base()
                .whitespace_normal()
                .text_color(muted)
                .child(label.to_string()),
        )
        .child(
            Button::new(SharedString::from(format!("held-remove-{index}")))
                .ghost()
                .small()
                .compact()
                .cursor_pointer()
                .label(locale::text("archivist.remove"))
                .on_click(on_root(&view, move |this, _: &ClickEvent, _, cx| {
                    if let Some(pane) = this.pane.as_mut() {
                        pane.dismiss_held_rows(index);
                    }
                    cx.notify();
                })),
        )
}

pub(super) fn file_rows(panel: &Panel, view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    let busy = panel.busy;
    let cards: Vec<AnyElement> = panel
        .files
        .iter()
        .enumerate()
        .map(|(index, file)| {
            file_card(index, &file.name, busy, muted, view.clone()).into_any_element()
        })
        .collect();
    div()
        .flex_shrink_0()
        .border_t_1()
        .border_color(border)
        .px_2()
        .py_2()
        .flex()
        .flex_col()
        .gap_2()
        .children(cards)
        .child(
            div()
                .text_base()
                .text_color(muted)
                .child(locale::text("archivist.files")),
        )
}

pub(super) fn file_card(
    index: usize,
    name: &str,
    busy: bool,
    muted: Hsla,
    view: WeakEntity<Root>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_base()
                .text_color(muted)
                .child(name.to_string()),
        )
        .child(
            Button::new(SharedString::from(format!("file-remove-{index}")))
                .ghost()
                .small()
                .compact()
                .cursor_pointer()
                .disabled(busy)
                .label(locale::text("archivist.remove"))
                .on_click(on_root(&view, move |this, _: &ClickEvent, _, cx| {
                    if let Some(pane) = this.pane.as_mut() {
                        pane.dismiss_archivist_file(index);
                    }
                    cx.notify();
                })),
        )
}

pub(super) fn composer(
    panel: &Panel,
    ready: bool,
    blocked: &'static str,
    busy: bool,
    danger: impl Into<Hsla>,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let border = cx.theme().sidebar_border;
    let danger = danger.into();
    div()
        .flex_shrink_0()
        .min_h(sidebar_footer_height())
        .border_t_1()
        .border_color(border)
        .px_2()
        .py(FOOTER_PAD_Y)
        .flex()
        .flex_col()
        .justify_center()
        .gap_2()
        .when(!ready, |column| {
            column.child(div().text_base().text_color(danger).child(blocked))
        })
        .child(
            div()
                .id("archivist-draft")
                .w_full()
                .on_action(on_root(&view, |this, action: &Enter, window, cx| {
                    if action.shift {
                        return;
                    }
                    cx.stop_propagation();
                    if let Some(pane) = this.pane.as_mut() {
                        pane.send_archivist(window, cx);
                    }
                    cx.notify();
                }))
                .child(
                    InputGroup::new("archivist-composer")
                        .large()
                        .w_full()
                        .input(Textarea::new(&panel.draft).min_h(px(0.)))
                        .addon(
                            InputGroupAddon::new("archivist-file-addon").child(
                                InputGroupButton::new("archivist-add-file")
                                    .small()
                                    .icon(IconName::FilePlus)
                                    .tooltip(locale::text("archivist.add_file"))
                                    .accessibility_label(locale::text("archivist.add_file"))
                                    .cursor_pointer()
                                    .disabled(busy)
                                    .on_click(on_root(&view, |this, _: &ClickEvent, _, cx| {
                                        if let Some(pane) = this.pane.as_mut() {
                                            pane.pick_archivist_files(cx);
                                        }
                                        cx.notify();
                                    })),
                            ),
                        )
                        .addon(
                            InputGroupAddon::new("archivist-send-addon")
                                .align(InputGroupAddonAlignment::InlineEnd)
                                .child(
                                    InputGroupButton::new("archivist-send")
                                        .small()
                                        .icon(IconName::Send)
                                        .tooltip(locale::text("archivist.send"))
                                        .accessibility_label(locale::text("archivist.send"))
                                        .cursor_pointer()
                                        .disabled(!ready || busy)
                                        .on_click(on_root(
                                            &view,
                                            |this, _: &ClickEvent, window, cx| {
                                                if let Some(pane) = this.pane.as_mut() {
                                                    pane.send_archivist(window, cx);
                                                }
                                                cx.notify();
                                            },
                                        )),
                                ),
                        ),
                ),
        )
}
