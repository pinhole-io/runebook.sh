//! Tasks from every note, and the dialog that writes one task line.
//!
//! The list is rebuilt from the vault index. The open note uses the editor body.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::rc::Rc;

use chrono::NaiveDate;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
use gpui_kit::component::input::{Escape, Input, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Sizable, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, Focusable, Hsla, MouseButton, MouseDownEvent, MouseUpEvent,
    SharedString, WeakEntity, Window, div, px, svg,
};

use super::names::dialog_footer;
use super::{EditorPane, NoteView};
use crate::chrome::panel_header;
use crate::locale;
use crate::{Root, on_root};
use runebook::{
    NoteId, TaskDate, TaskRef, body_line, collect_tasks, insert_task_at, new_task_line,
    parse_task_line, replace_line, rewrite_task, toggle_body_line,
};

mod target;

#[cfg(test)]
use target::naive_due;
use target::{Listed, arrange, draft, gather, open_task_dialog, task_target};

const TASK_CAP: usize = 200;
const TEXT_LIMIT: usize = 512;

/// The local calendar day. Tests pass a fixed date into the vault helpers.
pub(super) fn local_today() -> TaskDate {
    let date = jiff::Zoned::now().date();
    let year = u16::try_from(date.year()).unwrap_or(1);
    let month = u8::try_from(date.month()).unwrap_or(1);
    let day = u8::try_from(date.day()).unwrap_or(1);
    TaskDate::from_ymd(year, month, day)
        .unwrap_or_else(|| TaskDate::from_ymd(1970, 1, 1).expect("1970-01-01 is a calendar day"))
}

impl EditorPane {
    /// Open or close the task list. Opening it closes Settings.
    pub(super) fn toggle_tasks(&mut self, _window: &mut Window, _cx: &mut Context<Root>) {
        self.tasks_open = !self.tasks_open;
        if self.tasks_open && self.settings_open {
            self.settings_open = false;
            self.close_keys();
        }
    }

    /// Ask for a task, then write it into the open note.
    pub(crate) fn begin_task(&mut self, window: &mut Window, cx: &mut Context<Root>) {
        if self.open_note.is_none() {
            self.notice = Some(locale::text("media.open_note").to_string());
            return;
        }
        if let Err(err) = self.require_idle() {
            self.notice = Some(err);
            return;
        }
        let target = task_target(self, cx);
        open_task_dialog(target, window, cx);
    }

    /// Write the dialog into the open note.
    ///
    /// Returns whether a save should wait.
    pub(super) fn apply_task(
        &mut self,
        target: &TaskTarget,
        description: &str,
        due: &str,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Result<bool, String> {
        let (text, due) = draft(description, due)?;
        let next = match target.edit {
            TaskEdit::Insert { at } => {
                let line = new_task_line(&text, due);
                insert_task_at(&self.latest, at, &line)
            }
            TaskEdit::Replace { line } => {
                let current = body_line(&self.latest, line)
                    .ok_or_else(|| locale::text("tasks.missing").to_string())?;
                let rewritten = rewrite_task(current, &text, due)
                    .ok_or_else(|| locale::text("tasks.missing").to_string())?;
                replace_line(&self.latest, line, &rewritten)
                    .ok_or_else(|| locale::text("tasks.missing").to_string())?
            }
        };
        Ok(self.replace_body(next, window, cx))
    }

    /// Flip one task. The open note changes in the editor. A closed note is written.
    ///
    /// Returns whether a save of the open note should wait.
    pub(super) fn toggle_listed_task(
        &mut self,
        id: &NoteId,
        line: u32,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> bool {
        let today = local_today();
        if self.open_note.as_ref() == Some(id) {
            let Some(next) = toggle_body_line(&self.latest, line, today) else {
                return false;
            };
            return self.replace_body(next, window, cx);
        }
        if let Err(err) = self.require_idle() {
            self.notice = Some(err);
            return false;
        }
        let Ok(file) = self.vault.read(id) else {
            self.notice = Some(locale::text("archivist.read_failed").to_string());
            return false;
        };
        let (kind, body) = runebook::decode_note(&file);
        let Some(next_body) = toggle_body_line(body, line, today) else {
            return false;
        };
        let next = runebook::encode_note(kind, &next_body);
        if let Err(err) = self.vault.write(id, &next) {
            self.notice = Some(err.to_string());
            return false;
        }
        if let Err(err) = self.reload() {
            self.notice = Some(err.to_string());
        }
        false
    }
}

/// Where the dialog writes, plus the fields it shows.
#[derive(Clone)]
pub(super) struct TaskTarget {
    edit: TaskEdit,
    description: String,
    due: String,
}

#[derive(Clone, Copy)]
enum TaskEdit {
    Insert { at: usize },
    Replace { line: u32 },
}

pub(super) fn panel(pane: &EditorPane, view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    let background = cx.theme().background;
    let foreground = cx.theme().foreground;
    let (rows, more) = arrange(gather(pane), pane.tasks_show_done);
    let empty = rows.is_empty();
    div()
        .id("tasks-panel")
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(background)
        .text_color(foreground)
        .child(header(pane, view.clone(), border, cx))
        .child(
            div()
                .id("tasks-body")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .children(
                    rows.into_iter()
                        .map(|row| task_row(row, muted, view.clone(), cx)),
                )
                .when(empty, |column| {
                    column.child(
                        div()
                            .p_2()
                            .text_color(muted)
                            .child(locale::text("tasks.empty")),
                    )
                })
                .when(more, |column| {
                    column.child(
                        div()
                            .p_2()
                            .text_color(muted)
                            .child(locale::text("tasks.more")),
                    )
                }),
        )
}

fn header(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    border: impl Into<gpui_kit::Hsla>,
    cx: &App,
) -> impl IntoElement {
    let show = view.clone();
    panel_header(div().id("tasks-header").px_2().gap_2(), border.into())
        .child(div().px_2().child(locale::text("tasks.title")))
        .child(
            Switch::new("tasks-show-done")
                .checked(pane.tasks_show_done)
                .cursor_pointer()
                .accessibility_label(locale::text("tasks.show_done"))
                .tooltip(locale::text("tasks.show_done.desc"))
                .on_change(move |on, _, cx| {
                    show.update(cx, |root, cx| {
                        if let Some(pane) = root.pane.as_mut() {
                            pane.tasks_show_done = *on;
                        }
                        cx.notify();
                    })
                    .ok();
                }),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(locale::text("tasks.show_done")),
        )
        .child(div().flex_1())
        .child(
            Button::new("tasks-done")
                .ghost()
                .small()
                .cursor_pointer()
                .label(locale::text("settings.done"))
                .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                    if let Some(pane) = this.pane.as_mut() {
                        pane.toggle_tasks(window, cx);
                    }
                    cx.notify();
                })),
        )
}

fn task_row(
    row: Listed,
    muted: impl Into<gpui_kit::Hsla> + Copy,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let muted = muted.into();
    let hover = cx.theme().muted;
    let border = cx.theme().foreground;
    let empty = cx.theme().background;
    let id = row.id.clone();
    let line = row.line;
    let open_id = id.clone();
    div()
        .id(SharedString::from(format!(
            "task-row-{}-{line}",
            id.as_str()
        )))
        .w_full()
        .min_h(px(32.))
        .px_2()
        .flex()
        .items_center()
        .gap_2()
        .rounded_md()
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(on_root(&view, move |this, _: &ClickEvent, window, cx| {
            this.open_note(open_id.clone(), window, cx);
        }))
        .child(task_box(row.checked, id, line, border, empty, view))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(row_label(&row)),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_sm()
                .text_color(muted)
                .child(row.id.as_str().to_string()),
        )
}

fn row_label(row: &Listed) -> String {
    match row.due {
        Some(due) if row.text.is_empty() => due.to_string(),
        Some(due) => format!("{} · {due}", row.text),
        None => row.text.clone(),
    }
}

fn task_box(
    checked: bool,
    id: NoteId,
    line: u32,
    border: Hsla,
    empty: Hsla,
    view: WeakEntity<Root>,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!(
            "task-box-{}-{line}",
            id.as_str()
        )))
        .size(px(16.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(border)
        .bg(if checked { border } else { empty })
        .cursor_pointer()
        .when(checked, |mark| {
            mark.child(
                svg()
                    .path(IconName::Check.path())
                    .size(px(12.))
                    .text_color(empty),
            )
        })
        .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
        })
        .on_mouse_up(MouseButton::Left, |_: &MouseUpEvent, _, cx| {
            cx.stop_propagation();
        })
        .on_click(on_root(&view, move |this, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            let dirty = this
                .pane
                .as_mut()
                .is_some_and(|pane| pane.toggle_listed_task(&id, line, window, cx));
            if dirty {
                this.schedule_autosave(cx);
            }
            cx.notify();
        }))
}

#[cfg(test)]
mod tests;
