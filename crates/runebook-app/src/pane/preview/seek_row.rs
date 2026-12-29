use super::transport_player::Seek;
use super::*;

pub(super) fn seek_track(
    bar: Seek,
    bounds: Arc<Mutex<Bounds<Pixels>>>,
    view: WeakEntity<Root>,
) -> impl IntoElement + 'static {
    let Seek {
        index,
        href,
        kind,
        fraction,
        track,
        fill,
    } = bar;
    let paint_bounds = Arc::clone(&bounds);
    let down_bounds = Arc::clone(&bounds);
    let move_bounds = Arc::clone(&bounds);
    let move_href = href.clone();
    let up_href = href.clone();
    div()
        .id(SharedString::from(format!("seek-{index}")))
        .flex_1()
        .h(px(18.))
        .relative()
        .cursor_pointer()
        .child(
            canvas(
                move |area, _, _| {
                    let mut slot = match paint_bounds.lock() {
                        Ok(slot) => slot,
                        Err(err) => err.into_inner(),
                    };
                    *slot = area;
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(7.))
                .h(px(4.))
                .rounded_full()
                .bg(track)
                .child(
                    div()
                        .h_full()
                        .w(gpui_kit::relative(fraction))
                        .rounded_full()
                        .bg(fill),
                ),
        )
        .on_mouse_down(
            MouseButton::Left,
            on_root(&view, move |this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let Some(pane) = this.pane.as_mut() else {
                    return;
                };
                let area = match down_bounds.lock() {
                    Ok(area) => *area,
                    Err(err) => *err.into_inner(),
                };
                pane.begin_seek(&href, seek_ratio(area, event.position.x));
                cx.notify();
            }),
        )
        .on_mouse_move(on_root(
            &view,
            move |this, event: &MouseMoveEvent, _, cx| {
                let Some(pane) = this.pane.as_mut() else {
                    return;
                };
                let area = match move_bounds.lock() {
                    Ok(area) => *area,
                    Err(err) => *err.into_inner(),
                };
                pane.move_seek(&move_href, seek_ratio(area, event.position.x));
                cx.notify();
            },
        ))
        .on_mouse_up(
            MouseButton::Left,
            on_root(&view, move |this, _: &MouseUpEvent, window, cx| {
                cx.stop_propagation();
                if let Some(pane) = this.pane.as_mut() {
                    pane.finish_seek(&up_href, kind, window, cx);
                }
                cx.notify();
            }),
        )
}

pub(super) fn icon_hit(
    id: impl Into<SharedString>,
    icon: IconName,
    size: Pixels,
    tip: &'static str,
    on_down: impl Fn(&MouseDownEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement + 'static {
    div()
        .id(id.into())
        .p_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(svg().path(icon.path()).size(size))
        .on_mouse_down(MouseButton::Left, on_down)
        .on_mouse_up(MouseButton::Left, |_: &MouseUpEvent, _, cx| {
            cx.stop_propagation();
        })
}

pub(super) fn seek_ratio(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let width = f32::from(bounds.size.width);
    if width <= 0.0 {
        return 0.0;
    }
    let delta = f32::from(x) - f32::from(bounds.origin.x);
    (delta / width).clamp(0.0, 1.0)
}

pub(super) fn clock(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

impl Selectable for RowAnchor {
    fn selected(self, _: bool) -> Self {
        self
    }

    fn is_selected(&self) -> bool {
        false
    }

    fn open(self, _: bool) -> Self {
        self
    }

    fn is_open(&self) -> bool {
        false
    }
}

impl IntoElement for RowAnchor {
    type Element = AnyElement;

    fn into_element(self) -> Self::Element {
        self.row
    }
}

/// Actions for the selection. They float under the last selected row.
///
/// The row owns the second click. Outside dismiss would clear the selection
/// in the capture phase, and that same click would select the row again.
pub(super) fn row_actions(
    row: AnyElement,
    rewrite: Option<gpui_kit::Entity<gpui_kit::component::input::InputState>>,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    Popover::new("note-row-actions")
        .anchor(Anchor::TopLeft)
        .arrow(true)
        .open(true)
        .overlay_closable(false)
        .trigger_style(StyleRefinement::default().w_full())
        .on_open_change({
            let view = view.clone();
            move |open, window, cx| {
                if *open {
                    return;
                }
                // The popover can close during the row click. Clear after that update ends.
                let view = view.clone();
                window.defer(cx, move |_, cx| {
                    view.update(cx, |root, cx| {
                        if let Some(pane) = root.pane.as_mut() {
                            pane.clear_note_rows(cx);
                        }
                        cx.notify();
                    })
                    .ok();
                });
            }
        })
        .trigger(RowAnchor { row })
        .child(selection_menu(rewrite, view.clone(), cx))
}
