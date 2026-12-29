use super::seek_row::{clock, icon_hit, seek_ratio, seek_track};
use super::*;

pub(super) fn player(
    index: usize,
    clip: ClipPaint,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement + 'static {
    let ClipPaint {
        link,
        playing,
        frame,
        rendered,
        loading,
        ratio,
        position,
        duration,
        muted,
    } = clip;
    let href = link.href;
    let label = link.label;
    let kind = link.kind;
    let seek_bounds = Arc::new(Mutex::new(Bounds::default()));
    let finish_href = href.clone();
    let bar = transport(
        Transport {
            index,
            href: href.clone(),
            name: label,
            kind,
            playing,
            position,
            duration,
            muted,
            overlay: kind == ClipKind::Video,
        },
        &seek_bounds,
        view.clone(),
        cx,
    );
    if kind != ClipKind::Video {
        return div()
            .id(SharedString::from(format!("player-{index}")))
            .w_full()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_up(MouseButton::Left, |_: &MouseUpEvent, _, cx| {
                cx.stop_propagation();
            })
            .child(bar)
            .into_any_element();
    }
    let well = cx.theme().secondary;
    let ink = cx.theme().foreground;
    let play_href = href.clone();
    let seek_href = href.clone();
    let center_href = href.clone();
    let move_bounds = Arc::clone(&seek_bounds);
    div()
        .id(SharedString::from(format!("player-{index}")))
        .relative()
        .w_full()
        .min_w(px(0.))
        .aspect_ratio(ratio)
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            on_root(&view, move |this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if let Some(pane) = this.pane.as_mut() {
                    pane.toggle_playback(&play_href, kind, window, cx);
                }
                cx.notify();
            }),
        )
        .on_mouse_move(on_root(
            &view,
            move |this, event: &MouseMoveEvent, _, cx| {
                let Some(pane) = this.pane.as_mut() else {
                    return;
                };
                let bounds = match move_bounds.lock() {
                    Ok(bounds) => *bounds,
                    Err(err) => *err.into_inner(),
                };
                pane.move_seek(&seek_href, seek_ratio(bounds, event.position.x));
                cx.notify();
            },
        ))
        .on_mouse_up(
            MouseButton::Left,
            on_root(&view, move |this, _: &MouseUpEvent, window, cx| {
                cx.stop_propagation();
                if let Some(pane) = this.pane.as_mut() {
                    pane.finish_seek(&finish_href, kind, window, cx);
                }
                cx.notify();
            }),
        )
        .when(frame.is_none() && rendered.is_none(), |stage| {
            stage.bg(well)
        })
        .when_some(frame, |stage, image| stage.child(fitted(image)))
        .when_some(rendered, |stage, image| stage.child(fitted(image)))
        .when(loading, |stage| {
            stage.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(ink)
                    .child(locale::text("media.loading")),
            )
        })
        .when(!playing && !loading, |stage| {
            let href = center_href;
            stage.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_hit(
                        format!("center-play-{index}"),
                        IconName::Play,
                        px(28.),
                        locale::text("media.play"),
                        on_root(&view, move |this, _: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            if let Some(pane) = this.pane.as_mut() {
                                pane.toggle_playback(&href, kind, window, cx);
                            }
                            cx.notify();
                        }),
                    )),
            )
        })
        .child(bar)
        .into_any_element()
}

pub(super) struct Transport {
    pub(super) index: usize,
    pub(super) href: String,
    pub(super) name: String,
    pub(super) kind: ClipKind,
    pub(super) playing: bool,
    pub(super) position: Duration,
    pub(super) duration: Duration,
    pub(super) muted: bool,
    pub(super) overlay: bool,
}

pub(super) fn transport(
    bar: Transport,
    seek_bounds: &Arc<Mutex<Bounds<Pixels>>>,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement + 'static {
    let Transport {
        index,
        href,
        name,
        kind,
        playing,
        position,
        duration,
        muted,
        overlay,
    } = bar;
    let ink = cx.theme().foreground;
    let track = cx.theme().border;
    let fill = cx.theme().primary;
    let wash = cx.theme().background.opacity(0.82);
    let fraction = if duration.is_zero() {
        0.0
    } else {
        (position.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
    };
    let clock_label = format!("{} / {}", clock(position), clock(duration));
    let play_href = href.clone();
    let bounds = Arc::clone(seek_bounds);
    div()
        .id(SharedString::from(format!("transport-{index}")))
        .when(overlay, |row| row.absolute().bottom_0().left_0().right_0())
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .bg(wash)
        .text_color(ink)
        .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
        })
        .on_mouse_up(MouseButton::Left, |_: &MouseUpEvent, _, cx| {
            cx.stop_propagation();
        })
        .child(icon_hit(
            format!("play-{index}"),
            if playing {
                IconName::Pause
            } else {
                IconName::Play
            },
            px(16.),
            if playing {
                locale::text("media.pause")
            } else {
                locale::text("media.play")
            },
            on_root(&view, move |this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if let Some(pane) = this.pane.as_mut() {
                    pane.toggle_playback(&play_href, kind, window, cx);
                }
                cx.notify();
            }),
        ))
        .when(!overlay, |row| row.child(div().text_sm().child(name)))
        .child(div().text_xs().w(px(92.)).child(clock_label))
        .child(seek_track(
            Seek {
                index,
                href,
                kind,
                fraction,
                track,
                fill,
            },
            bounds,
            view.clone(),
        ))
        .child(icon_hit(
            format!("mute-{index}"),
            if muted {
                IconName::VolumeX
            } else {
                IconName::Volume2
            },
            px(16.),
            if muted {
                locale::text("media.unmute")
            } else {
                locale::text("media.mute")
            },
            on_root(&view, move |this, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(pane) = this.pane.as_mut() {
                    pane.toggle_mute();
                }
                cx.notify();
            }),
        ))
}

pub(super) struct Seek {
    pub(super) index: usize,
    pub(super) href: String,
    pub(super) kind: ClipKind,
    pub(super) fraction: f32,
    pub(super) track: gpui_kit::Hsla,
    pub(super) fill: gpui_kit::Hsla,
}
