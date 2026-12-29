use super::*;

pub(super) fn open_task_dialog(target: TaskTarget, window: &mut Window, cx: &mut Context<Root>) {
    let view = cx.weak_entity();
    let description = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(locale::text("tasks.description"))
            .default_value(target.description.clone())
    });
    let due = cx.new(|cx| {
        let mut state = DatePickerState::new(window, cx).date_format("%Y-%m-%d");
        if let Some(date) = naive_due(&target.due) {
            state.set_date(date, window, cx);
        }
        state
    });
    let error = Rc::new(RefCell::new(None::<String>));
    let initial_focus = Cell::new(true);
    let title = if matches!(target.edit, TaskEdit::Replace { .. }) {
        locale::text("tasks.edit")
    } else {
        locale::text("tasks.insert")
    };
    let confirm = if matches!(target.edit, TaskEdit::Replace { .. }) {
        locale::text("tasks.save")
    } else {
        locale::text("dialog.create")
    };
    window.open_alert_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            description.focus_handle(cx).focus(window, cx);
        }
        let message = error.borrow().clone();
        let danger = cx.theme().danger;
        let description_ok = description.clone();
        let due_ok = due.clone();
        let error_ok = error.clone();
        let target = target.clone();
        let view = view.clone();
        dialog
            .title(title)
            .confirm()
            .width(px(420.))
            .footer(dialog_footer(
                locale::text("dialog.cancel"),
                confirm,
                ButtonVariant::Primary,
            ))
            .child(
                div()
                    .id("task-dialog")
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .on_action(|_: &Escape, window, cx| {
                        cx.stop_propagation();
                        window.close_dialog(cx);
                    })
                    .child(Input::new(&description).w_full())
                    .child(
                        DatePicker::new(&due)
                            .placeholder(locale::text("tasks.due"))
                            .cleanable(true)
                            .w_full(),
                    )
                    .when_some(message, |column, message| {
                        column.child(div().text_sm().text_color(danger).child(message))
                    }),
            )
            .on_ok(move |_event, window, cx| {
                let description = description_ok.read(cx).value().to_string();
                let due = due_ok
                    .read(cx)
                    .date()
                    .format("%Y-%m-%d")
                    .map(|text| text.to_string())
                    .unwrap_or_default();
                view.update(cx, |root, cx| {
                    let Some(pane) = root.pane.as_mut() else {
                        return true;
                    };
                    match pane.apply_task(&target, &description, &due, window, cx) {
                        Ok(dirty) => {
                            if dirty {
                                root.schedule_autosave(cx);
                            }
                            cx.notify();
                            true
                        }
                        Err(err) => {
                            *error_ok.borrow_mut() = Some(err);
                            cx.notify();
                            false
                        }
                    }
                })
                .unwrap_or(true)
            })
    });
}

pub(super) fn task_target(pane: &EditorPane, cx: &App) -> TaskTarget {
    let preview = pane.note_view == NoteView::Preview && !pane.research_note_open();
    if preview {
        if let Some(target) = preview_target(pane) {
            return target;
        }
        return blank(TaskEdit::Insert {
            at: pane.latest.len(),
        });
    }
    cursor_target(pane, cx)
}

pub(super) fn preview_target(pane: &EditorPane) -> Option<TaskTarget> {
    let gesture = pane.row_gesture.as_ref()?;
    let rows = super::super::split_rows(&pane.latest);
    let (_, hi) = gesture.bounds(rows.len())?;
    let row = rows[hi];
    let slice = pane.latest.get(row.start..row.end)?;
    let line_end = slice.find('\n').unwrap_or(slice.len());
    let raw = &slice[..line_end];
    let logical = raw.strip_suffix('\r').unwrap_or(raw);
    let line = line_index(&pane.latest, row.start);
    if parse_task_line(logical).is_some() {
        Some(filled(TaskEdit::Replace { line }, Some(logical)))
    } else {
        Some(blank(TaskEdit::Insert { at: row.end }))
    }
}

pub(super) fn cursor_target(pane: &EditorPane, cx: &App) -> TaskTarget {
    let editor = pane.editor.read(cx);
    let body = editor.value().to_string();
    let at = editor.selected_range().start.min(body.len());
    let line = line_index(&body, at);
    let text = body_line(&body, line);
    if text.is_some_and(|line| parse_task_line(line).is_some()) {
        filled(TaskEdit::Replace { line }, text)
    } else {
        blank(TaskEdit::Insert { at })
    }
}

pub(super) fn filled(edit: TaskEdit, line: Option<&str>) -> TaskTarget {
    let task = line.and_then(parse_task_line);
    TaskTarget {
        edit,
        description: task
            .as_ref()
            .map(|task| task.text.clone())
            .unwrap_or_default(),
        due: task
            .and_then(|task| task.due)
            .map(|date| date.to_string())
            .unwrap_or_default(),
    }
}

pub(super) fn blank(edit: TaskEdit) -> TaskTarget {
    TaskTarget {
        edit,
        description: String::new(),
        due: String::new(),
    }
}

pub(super) fn naive_due(text: &str) -> Option<NaiveDate> {
    let date = TaskDate::parse(text.trim())?;
    let text = date.to_string();
    let mut parts = text.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    NaiveDate::from_ymd_opt(year, month, day)
}

pub(super) fn draft(description: &str, due: &str) -> Result<(String, Option<TaskDate>), String> {
    let description = description.trim();
    if description.is_empty() || description.contains(['\n', '\r']) {
        return Err(locale::text("tasks.need_text").to_string());
    }
    if description.chars().count() > TEXT_LIMIT {
        return Err(locale::text("notice.value_long").to_string());
    }
    let due = due.trim();
    if due.is_empty() {
        return Ok((description.to_string(), None));
    }
    let due = TaskDate::parse(due).ok_or_else(|| locale::text("tasks.due_bad").to_string())?;
    Ok((description.to_string(), Some(due)))
}

pub(super) fn line_index(body: &str, at: usize) -> u32 {
    let at = at.min(body.len());
    let at = floor_char(body, at);
    body[..at].bytes().filter(|byte| *byte == b'\n').count() as u32
}

pub(super) fn floor_char(text: &str, mut offset: usize) -> usize {
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

pub(super) struct Listed {
    pub(super) id: NoteId,
    pub(super) line: u32,
    pub(super) checked: bool,
    pub(super) text: String,
    pub(super) due: Option<TaskDate>,
}

pub(super) fn gather(pane: &EditorPane) -> Vec<Listed> {
    let mut rows = Vec::new();
    for id in pane.index.ids() {
        let owned: Vec<TaskRef> = if pane.open_note.as_ref() == Some(id) {
            collect_tasks(&pane.latest)
        } else {
            pane.index.tasks(id).to_vec()
        };
        for task in owned {
            rows.push(Listed {
                id: id.clone(),
                line: task.line,
                checked: task.checked,
                text: task.text,
                due: task.due,
            });
        }
    }
    rows
}

pub(super) fn arrange(mut rows: Vec<Listed>, show_done: bool) -> (Vec<Listed>, bool) {
    if !show_done {
        rows.retain(|row| !row.checked);
    }
    rows.sort_by(|left, right| {
        due_order(left.due, right.due)
            .then_with(|| left.id.cmp(&right.id))
            .then_with(|| left.line.cmp(&right.line))
    });
    let more = rows.len() > TASK_CAP;
    rows.truncate(TASK_CAP);
    (rows, more)
}

pub(super) fn due_order(left: Option<TaskDate>, right: Option<TaskDate>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => left.cmp(&right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}
