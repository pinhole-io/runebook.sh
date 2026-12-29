//! Preview rows.
//!
//! A click selects one row. A second plain click on that selection clears it.
//! A drag or a shift-click extends the range.
//! The actions float over the note when the pointer goes up.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Enter, Escape, Input};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Disableable, Selectable, Sizable};
use gpui_kit::prelude::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Image, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, RenderImage, SharedString, StyleRefinement, WeakEntity,
    canvas, div, img, px, rems, svg,
};
use runebook::parse_task_line;

use super::EditorPane;
use super::rows::split_rows;
use crate::Root;
use crate::locale;
use crate::on_root;
use crate::playback::{ClipKind, MediaLink};

mod menu;
mod seek_row;
mod transport_player;

pub(super) use menu::selection_menu;
use menu::task_box;
use seek_row::row_actions;
use transport_player::player;

/// Schedule poster and timing work for the preview. Call this before the row paint.
pub(crate) fn queue_clips(pane: &EditorPane, view: WeakEntity<Root>, cx: &mut App) {
    if pane.settings_open || pane.note_view != super::NoteView::Preview {
        return;
    }
    for row in split_rows(&pane.latest) {
        let slice = &pane.latest[row.start..row.end];
        let Some(link) = crate::playback::media_link(slice) else {
            continue;
        };
        if link.kind == ClipKind::Video
            && pane.picture(&link.href).is_none()
            && !pane.poster_started(&link.href)
        {
            let href = link.href.clone();
            let view = view.clone();
            cx.defer(move |cx| {
                view.update(cx, |root, cx| {
                    if let Some(pane) = root.pane.as_mut() {
                        pane.request_poster(&href, cx);
                    }
                })
                .ok();
            });
        }
        if !pane.has_timing(&link.href) {
            let href = link.href.clone();
            let view = view.clone();
            cx.defer(move |cx| {
                view.update(cx, |root, cx| {
                    if let Some(pane) = root.pane.as_mut() {
                        pane.ensure_timing(&href, cx);
                    }
                })
                .ok();
            });
        }
    }
}

pub(super) fn surface(pane: &EditorPane, view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let slices: Vec<String> = split_rows(&pane.latest)
        .into_iter()
        .map(|row| pane.latest[row.start..row.end].to_string())
        .collect();
    let bounds = pane
        .row_gesture
        .as_ref()
        .and_then(|gesture| gesture.bounds(slices.len()));
    let menu = bounds.is_some()
        && pane
            .row_gesture
            .as_ref()
            .is_some_and(|gesture| gesture.menu_open());
    let menu_at = bounds.map(|(_, hi)| hi);
    let rewrite = pane.row_rewrite.clone();
    let selection = cx.theme().selection;
    let hover = cx.theme().list_hover;

    let images = pane
        .open_note
        .as_ref()
        .map(|note| crate::markdown_view::ImageRoots {
            vault: pane.vault.clone(),
            note: note.clone(),
        });
    let mut body: Vec<AnyElement> = Vec::with_capacity(slices.len() + 1);
    for (index, slice) in slices.iter().enumerate() {
        let room_before = super::rows::heading_needs_room(
            index.checked_sub(1).map(|prev| slices[prev].as_str()),
            slice,
        );
        let selected = bounds.is_some_and(|(lo, hi)| index >= lo && index <= hi);
        let (checked, source) = row_source(slice);
        let pad = super::rows::list_pad(slice);
        let clip = crate::playback::media_link(slice).map(|link| {
            let playing = pane.playing_href() == Some(link.href.as_str());
            let poster = pane.picture(&link.href);
            let rendered = pane.live_picture(&link.href);
            let loading = pane.is_loading(&link.href);
            let ratio = pane
                .film_ratio(&link.href)
                .or_else(|| {
                    poster
                        .as_ref()
                        .and_then(|image| crate::playback::jpeg_ratio(&image.bytes))
                })
                .unwrap_or(16.0 / 9.0);
            let frame = if rendered.is_some() { None } else { poster };
            let position = pane.clip_position(&link.href);
            let duration = pane.clip_duration(&link.href);
            let muted = pane.media_muted();
            ClipPaint {
                link,
                playing,
                frame,
                rendered,
                loading,
                ratio,
                position,
                duration,
                muted,
            }
        });
        let prepared = runebook_preview::prepare(&pane.latest, &source);
        let row = note_row(
            index,
            room_before,
            RowText {
                source: prepared.source,
                hide_anchors: prepared.hide_anchors,
                pad,
                images: images.clone(),
            },
            RowPaint {
                selected,
                selection,
                hover,
                checked,
            },
            clip,
            view.clone(),
            cx,
        )
        .into_any_element();
        if menu && menu_at == Some(index) {
            body.push(row_actions(row, rewrite.clone(), view.clone(), cx).into_any_element());
        } else {
            body.push(row);
        }
    }

    let focus = pane.preview_focus.clone();
    div()
        .id("preview")
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_y_scroll()
        .p_4()
        .flex()
        .flex_col()
        .track_focus(&focus)
        .on_action(on_root(
            &view,
            |this, _: &gpui_kit::base::input::Copy, _, cx| {
                let copied = this
                    .pane
                    .as_ref()
                    .is_some_and(|pane| pane.copy_selected_rows(cx));
                if !copied {
                    cx.propagate();
                }
            },
        ))
        .on_mouse_down(
            MouseButton::Left,
            on_root(&view, |this, _: &MouseDownEvent, _, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.clear_note_rows(cx);
                }
                cx.notify();
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            on_root(&view, |this, _: &MouseUpEvent, window, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.release_note_row(window, cx);
                }
                cx.notify();
            }),
        )
        .children(body)
}

/// The preview draws its own box, so the row text omits the task marker.
fn row_source(slice: &str) -> (Option<bool>, String) {
    let line_end = slice.find('\n').unwrap_or(slice.len());
    let raw = &slice[..line_end];
    let logical = raw.strip_suffix('\r').unwrap_or(raw);
    let Some(task) = parse_task_line(logical) else {
        return (None, slice.to_string());
    };
    let mut shown = task.preview_text();
    shown.push_str(&slice[line_end..]);
    (Some(task.checked), shown)
}

struct RowPaint {
    selected: bool,
    selection: gpui_kit::Hsla,
    hover: gpui_kit::Hsla,
    checked: Option<bool>,
}

struct ClipPaint {
    link: MediaLink,
    playing: bool,
    frame: Option<Arc<Image>>,
    rendered: Option<Arc<RenderImage>>,
    loading: bool,
    ratio: f32,
    position: Duration,
    duration: Duration,
    muted: bool,
}

struct RowText {
    source: String,
    hide_anchors: bool,
    pad: f32,
    images: Option<crate::markdown_view::ImageRoots>,
}

fn note_row(
    index: usize,
    room_before: bool,
    text: RowText,
    paint: RowPaint,
    clip: Option<ClipPaint>,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let RowText {
        source,
        hide_anchors,
        pad,
        images,
    } = text;
    let RowPaint {
        selected,
        selection,
        hover,
        checked,
    } = paint;
    let is_task = checked.is_some();
    let before = crate::theme::note_spacing().heading_before;
    div()
        .id(SharedString::from(format!("note-row-{index}")))
        .w_full()
        .min_w(px(0.))
        .px_2()
        .py(px(2.))
        .when(room_before, |row| row.mt(rems(before)))
        .flex()
        .items_start()
        .rounded_md()
        .cursor_pointer()
        .when(selected, |row| row.bg(selection))
        .when(!selected, |row| row.hover(move |style| style.bg(hover)))
        .when_some(checked, |row, checked| {
            row.child(task_box(index, checked, pad, view.clone(), cx))
        })
        .on_mouse_down(
            MouseButton::Left,
            on_root(&view, move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if let Some(pane) = this.pane.as_mut() {
                    pane.press_note_row(index, event.modifiers.shift, window, cx);
                }
                cx.notify();
            }),
        )
        .on_mouse_move(on_root(&view, move |this, _: &MouseMoveEvent, _, cx| {
            let changed = this
                .pane
                .as_mut()
                .is_some_and(|pane| pane.drag_note_row(index));
            if changed {
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            on_root(&view, |this, _: &MouseUpEvent, window, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.release_note_row(window, cx);
                }
                cx.notify();
            }),
        )
        .child(match clip {
            Some(clip) => player(index, clip, view.clone(), cx).into_any_element(),
            None => div()
                .flex_1()
                .min_w(px(0.))
                .pl(px(if is_task { 0. } else { pad }))
                .child(
                    crate::markdown_view::view(
                        SharedString::from(format!("note-row-text-{index}")),
                        source,
                        images,
                        hide_anchors,
                        cx,
                    )
                    .w_full()
                    .selectable(false)
                    .on_link_click(move |url, _, window, cx| {
                        let url = url.to_string();
                        view.update(cx, |this, cx| {
                            this.follow_link(&url, window, cx);
                        })
                        .ok();
                    }),
                )
                .into_any_element(),
        })
}

fn fitted(source: impl Into<gpui_kit::ImageSource> + 'static) -> impl IntoElement {
    div().absolute().inset_0().overflow_hidden().child(
        img(source)
            .w_full()
            .h_full()
            .object_fit(gpui_kit::ObjectFit::Fill),
    )
}

/// The selected row, used only to anchor the action popover.
struct RowAnchor {
    row: AnyElement,
}

#[cfg(test)]
mod tests;
