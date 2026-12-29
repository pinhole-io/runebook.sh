//! Right-hand Archivist column.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{
    Enter, InputGroup, InputGroupAddon, InputGroupAddonAlignment, InputGroupButton, Textarea,
};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Hsla, MouseButton, SharedString, WeakEntity, div, px};

use super::Panel;
use crate::Root;
use crate::chrome::{FOOTER_PAD_Y, SIDEBAR_MIN_WIDTH, panel_header, sidebar_footer_height};
use crate::locale;
use crate::on_root;

mod card;

use card::{composer, file_rows, held_rows};

pub(crate) fn column(
    panel: &Panel,
    ready: bool,
    blocked: &'static str,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let border = cx.theme().sidebar_border;
    let sidebar = cx.theme().sidebar;
    let foreground = cx.theme().sidebar_foreground;
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    let busy = panel.busy;

    div()
        .id("archivist")
        .size_full()
        .min_h(px(0.))
        .min_w(SIDEBAR_MIN_WIDTH)
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(sidebar)
        .text_color(foreground)
        .child(archivist_header(border, view.clone()))
        .child(transcript(panel, muted, danger, busy, cx))
        .when(!panel.held.is_empty(), |column| {
            column.child(held_rows(panel, view.clone(), cx))
        })
        .when(!panel.files.is_empty(), |column| {
            column.child(file_rows(panel, view.clone(), cx))
        })
        .child(composer(panel, ready, blocked, busy, danger, view, cx))
}

fn archivist_header(border: Hsla, view: WeakEntity<Root>) -> impl IntoElement {
    let header = panel_header(div().id("archivist-header").px_2().text_base(), border)
        .child(
            div()
                .id("archivist-drag")
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .min_w(px(0.))
                .on_mouse_down(MouseButton::Left, |_, window, _| {
                    window.start_window_move();
                })
                .child(locale::text("archivist.title")),
        )
        .child(clear_button(view.clone()));
    #[cfg(target_os = "linux")]
    let header = header.child(window_controls(view));
    header
}

#[cfg(target_os = "linux")]
fn window_controls(view: WeakEntity<Root>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .ml_2()
        .child(window_button(
            "window-minimize",
            IconName::WindowMinimize,
            |window| window.minimize_window(),
        ))
        .child(window_button(
            "window-maximize",
            IconName::WindowMaximize,
            |window| window.zoom_window(),
        ))
        .child(
            Button::new("window-close")
                .ghost()
                .small()
                .flex_shrink_0()
                .cursor_pointer()
                .icon(IconName::WindowClose)
                .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                    this.flush(cx);
                    window.remove_window();
                })),
        )
}

#[cfg(target_os = "linux")]
fn window_button(
    id: &'static str,
    icon: IconName,
    action: impl Fn(&mut gpui_kit::Window) + 'static,
) -> impl IntoElement {
    Button::new(id)
        .ghost()
        .small()
        .flex_shrink_0()
        .cursor_pointer()
        .icon(icon)
        .on_click(move |_: &ClickEvent, window, _| action(window))
}

fn clear_button(view: WeakEntity<Root>) -> impl IntoElement {
    Button::new("archivist-clear")
        .ghost()
        .small()
        .flex_shrink_0()
        .cursor_pointer()
        .label(locale::text("archivist.clear"))
        .on_click(on_root(&view, |this, _: &ClickEvent, _, cx| {
            if let Some(pane) = this.pane.as_mut() {
                pane.clear_archivist();
            }
            cx.notify();
        }))
}

fn transcript(
    panel: &Panel,
    muted: impl Into<Hsla>,
    danger: impl Into<Hsla>,
    busy: bool,
    cx: &App,
) -> impl IntoElement {
    let muted = muted.into();
    let danger = danger.into();
    let empty = panel.lines.is_empty();
    let scroll = panel.log_scroll.clone();
    div()
        .id("archivist-log")
        .flex_1()
        .min_h(px(0.))
        .overflow_hidden()
        .relative()
        .child(
            div()
                .id("archivist-log-area")
                .size_full()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(
                    div()
                        .id("archivist-log-content")
                        .w_full()
                        .flex_none()
                        .h_auto()
                        .min_h_full()
                        .pt_2()
                        .pb_4()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .when(empty && !busy, |log| {
                            log.child(
                                div()
                                    .px_2()
                                    .text_base()
                                    .text_color(muted)
                                    .child(locale::text("archivist.empty")),
                            )
                        })
                        .children(
                            panel
                                .lines
                                .iter()
                                .enumerate()
                                .map(|(index, line)| line_block(index, line, muted, danger, cx)),
                        )
                        .when(busy && live_visible(&panel.live), |log| {
                            log.child(live_block(&panel.live_rendered, muted, cx))
                        })
                        .when(busy, |log| {
                            log.child(
                                div()
                                    .px_2()
                                    .text_base()
                                    .text_color(muted)
                                    .child(locale::text("archivist.working")),
                            )
                        }),
                ),
        )
        .child(
            div().absolute().inset_0().child(
                Scrollbar::vertical(&scroll)
                    .id("archivist-log-bar")
                    .viewport_from_layout(),
            ),
        )
}

fn live_visible(live: &super::LiveText) -> bool {
    !live.thinking.trim().is_empty() || !live.body.trim().is_empty()
}

fn line_block(index: usize, line: &super::Line, muted: Hsla, danger: Hsla, cx: &App) -> AnyElement {
    match line {
        super::Line::User(text) => {
            plain_block(locale::text("archivist.you"), text, muted, muted).into_any_element()
        }
        super::Line::Error(text) => {
            plain_block(locale::text("archivist.title"), text, danger, danger).into_any_element()
        }
        super::Line::Archivist { thinking, body } => {
            let thinking = thinking.clone();
            let body = body.clone();
            div()
                .px_2()
                .w_full()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap_3()
                .when(!thinking.trim().is_empty(), |block| {
                    block.child(thinking_block(
                        SharedString::from(format!("archivist-{index}-thinking")),
                        thinking.clone(),
                        muted,
                        cx,
                    ))
                })
                .when(!body.trim().is_empty(), |block| {
                    block.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(muted)
                                    .child(locale::text("archivist.title")),
                            )
                            .child(markdown_block(
                                SharedString::from(format!("archivist-{index}-body")),
                                body.clone(),
                                cx,
                            )),
                    )
                })
                .into_any_element()
        }
    }
}

fn live_block(live: &super::RenderedMarkdown, muted: Hsla, cx: &App) -> impl IntoElement {
    let thinking = live.thinking.clone();
    let body = live.body.clone();
    div()
        .px_2()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap_3()
        .when(!thinking.trim().is_empty(), |block| {
            block.child(thinking_block(
                SharedString::from("archivist-live-thinking"),
                thinking.clone(),
                muted,
                cx,
            ))
        })
        .when(!body.trim().is_empty(), |block| {
            block.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_base()
                            .text_color(muted)
                            .child(locale::text("archivist.title")),
                    )
                    .child(markdown_block(
                        SharedString::from("archivist-live-body"),
                        body.clone(),
                        cx,
                    )),
            )
        })
}

fn thinking_block(id: SharedString, text: SharedString, muted: Hsla, cx: &App) -> impl IntoElement {
    div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap_1()
        .opacity(0.75)
        .child(
            div()
                .text_base()
                .text_color(muted)
                .child(locale::text("archivist.thinking")),
        )
        .child(markdown_block(id, text, cx))
}

fn markdown_block(id: SharedString, source: SharedString, cx: &App) -> impl IntoElement {
    div()
        .w_full()
        .min_w(px(0.))
        .text_base()
        .child(crate::mermaid::view(id, source, cx))
}

fn plain_block(
    label: &'static str,
    body: &str,
    label_color: Hsla,
    body_color: Hsla,
) -> impl IntoElement {
    div()
        .px_2()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_base().text_color(label_color).child(label))
        .child(
            div()
                .text_base()
                .w_full()
                .min_w(px(0.))
                .whitespace_normal()
                .text_color(body_color)
                .child(body.to_string()),
        )
}
