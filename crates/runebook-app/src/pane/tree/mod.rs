//! The file tree for the open vault.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Enter, Escape, Input, InputState};
#[cfg(target_os = "macos")]
use gpui_kit::component::menu::ContextMenuExt;
#[cfg(target_os = "macos")]
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt, App, ClickEvent, Context, Hsla, MouseButton, Render, SharedString,
    Transformation, WeakEntity, Window, black, div, img, px, size, svg,
};

use super::{EditorPane, NameAction, Prompt, TreeSelection};
use crate::chrome::{FOOTER_PAD_Y, FOOTER_ROW_HEIGHT, panel_header};
use runebook::NoteKind;

use crate::locale;
use crate::{NewNote, OpenVault, Root, on_root};

mod render;
mod search_folder;

use render::{create_actions, file_list};
pub(super) use search_folder::note_icon;
use search_folder::{search_field, vault_heading};

/// Which capture is live on one note in the file tree.
#[derive(Clone, Copy)]
enum RowCapture {
    Voice,
    Screen,
}

/// The note that owns the live capture. Transcribing and saving stay unmarked.
fn row_capture(pane: &EditorPane) -> Option<(runebook::NoteId, RowCapture)> {
    let id = pane.recording_note.clone()?;
    if pane.voice_recording() {
        Some((id, RowCapture::Voice))
    } else if pane.screen_recording() {
        Some((id, RowCapture::Screen))
    } else {
        None
    }
}

/// A live capture uses the same icon slot as the other notes. A click stops it.
/// The glyph pulses larger than that slot. The slot itself does not move.
fn record_mark(
    capture: RowCapture,
    key: &str,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("record-{key}")))
        .flex_shrink_0()
        .cursor_pointer()
        .child(RecordDot {
            color: cx.theme().danger,
        })
        .aria_label(locale::text("toolbar.stop_recording"))
        .tooltip(|window, cx| {
            Tooltip::new(locale::text("toolbar.stop_recording")).build(window, cx)
        })
        .on_click(on_root(&view, move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            if let Some(pane) = this.pane.as_mut() {
                match capture {
                    RowCapture::Voice => pane.toggle_voice(cx),
                    RowCapture::Screen => pane.toggle_screen(cx),
                }
            }
            cx.notify();
        }))
}

/// Red record mark at the same size as a note icon.
/// The scale starts at 1 so reduced motion still shows a normal icon.
#[derive(gpui_kit::IntoElement)]
struct RecordDot {
    color: Hsla,
}

impl RenderOnce for RecordDot {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let text = window.text_style();
        svg()
            .path(IconName::CircleDot.path())
            .flex_shrink_0()
            .size(text.font_size.to_pixels(window.rem_size()))
            .text_color(self.color)
            .with_animation(
                "record-pulse",
                Animation::new(Duration::from_millis(1400))
                    .repeat()
                    .with_max_fps(30.0),
                |icon, delta| {
                    let wave = (delta * std::f32::consts::PI).sin();
                    let scale = 1.0 + 0.16 * wave;
                    icon.with_transformation(Transformation::scale(size(scale, scale)))
                },
            )
    }
}

fn row_actions(
    key: &str,
    selected: bool,
    selection: TreeSelection,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let group = SharedString::from(format!("row-{key}"));
    let rename_selection = selection.clone();
    let delete_selection = selection;
    let danger = cx.theme().danger;
    let hover = cx.theme().danger_hover;
    let delete_group = SharedString::from(format!("delete-{key}"));
    div()
        .ml_auto()
        .flex()
        .flex_shrink_0()
        .items_center()
        .when(!selected, |this| {
            this.opacity(0.)
                .group_hover(group, |style| style.opacity(1.))
        })
        .child(
            Button::new(SharedString::from(format!("rename-{key}")))
                .ghost()
                .cursor_pointer()
                .small()
                .compact()
                .icon(IconName::PenLine)
                .tooltip(locale::text("toolbar.rename"))
                .accessibility_label(locale::text("toolbar.rename"))
                .on_click(on_root(&view, move |this, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(pane) = this.pane.as_mut() {
                        pane.tree_selection = rename_selection.clone();
                        pane.begin_rename(window, cx);
                    }
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("delete-{key}")))
                .group(delete_group.clone())
                .size_6()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded_sm()
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .active(move |style| style.bg(hover))
                .child(
                    svg()
                        .path(IconName::Trash.path())
                        .size_3p5()
                        .flex_shrink_0()
                        .text_color(danger)
                        .group_hover(delete_group, |style| style.text_color(black())),
                )
                .aria_label(locale::text("toolbar.delete"))
                .tooltip(|window, cx| {
                    Tooltip::new(locale::text("toolbar.delete")).build(window, cx)
                })
                .on_click(on_root(&view, move |this, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(pane) = this.pane.as_mut() {
                        pane.tree_selection = delete_selection.clone();
                        pane.begin_delete(window, cx);
                    }
                    cx.notify();
                })),
        )
}

pub(crate) fn files(pane: &EditorPane, view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let selected = pane.tree_selection.clone();
    let entries = pane.tree.children.clone();
    let query_live = pane
        .search
        .as_ref()
        .is_some_and(|input| !input.read(cx).value().trim().is_empty());
    let sidebar = cx.theme().sidebar;
    let foreground = cx.theme().sidebar_foreground;
    div()
        .id("file-tree")
        .size_full()
        .min_h(px(0.))
        .min_w(crate::chrome::SIDEBAR_MIN_WIDTH)
        .overflow_hidden()
        .flex()
        .flex_col()
        .bg(sidebar)
        .text_color(foreground)
        .child(vault_heading(pane, cx))
        .when_some(pane.search.clone(), |column, input| {
            column.child(search_field(&input, view.clone(), cx))
        })
        .child(create_actions(view.clone(), cx))
        .child(file_list(
            pane,
            &entries,
            &selected,
            query_live,
            view.clone(),
            cx,
        ))
        .child(super::research::cards(pane, view.clone(), cx))
        .child(sidebar_footer(pane, view, cx))
}

fn sidebar_footer(pane: &EditorPane, view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let border = cx.theme().sidebar_border;
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(border)
        .py(FOOTER_PAD_Y)
        .child(
            footer_row(
                "tasks",
                IconName::ListTodo,
                locale::text("toolbar.tasks"),
                pane.tasks_open,
                cx,
            )
            .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.toggle_tasks(window, cx);
                }
                cx.notify();
            })),
        )
        .child(
            footer_row(
                "open-another",
                IconName::FolderOpen,
                locale::text("toolbar.open_vault"),
                false,
                cx,
            )
            .tooltip(|window, cx| {
                Tooltip::new(locale::text("toolbar.open_vault"))
                    .action(&OpenVault, None)
                    .build(window, cx)
            })
            .on_click(on_root(&view, |this, _: &ClickEvent, _, cx| {
                this.pick_vault(false, cx);
            })),
        )
        .child(
            footer_row(
                "settings",
                IconName::Settings,
                locale::text("toolbar.settings"),
                pane.settings_open,
                cx,
            )
            .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.toggle_settings(window, cx);
                }
                cx.notify();
            })),
        )
}

/// One sidebar action, aligned with a note row.
fn footer_row(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    active: bool,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let hover = cx.theme().sidebar_accent;
    let sidebar = cx.theme().sidebar;
    let foreground = cx.theme().sidebar_foreground;
    let accent = cx.theme().sidebar_accent;
    let accent_foreground = cx.theme().sidebar_accent_foreground;
    div()
        .id(id)
        .pl(px(8.))
        .pr_2()
        .min_h(FOOTER_ROW_HEIGHT)
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(if active { accent } else { sidebar })
        .text_color(if active {
            accent_foreground
        } else {
            foreground
        })
        .hover(move |style| style.bg(hover))
        .child(icon)
        .child(label)
}
