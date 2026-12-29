//! Search, create, rename, and delete for notes and folders.

use gpui_kit::component::input::Escape;

use super::*;

mod note;

pub(super) fn search_notice() -> &'static str {
    locale::text("search.failed")
}

/// Opens the create dialog.
///
/// The dialog builder runs again each time the layer redraws, so the error
/// lives in a cell the confirm callback can fill.
pub(super) fn open_create_dialog(
    title: &'static str,
    seed: String,
    action: NameAction,
    window: &mut Window,
    cx: &mut Context<Root>,
) {
    let view = cx.weak_entity();
    let input = cx.new(|cx| InputState::new(window, cx).default_value(seed));
    let error = Rc::new(RefCell::new(None::<String>));
    let initial_focus = Cell::new(true);
    window.open_alert_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let message = error.borrow().clone();
        let danger = cx.theme().danger;
        let input_for_ok = input.clone();
        let error_for_ok = error.clone();
        let action = action.clone();
        let view = view.clone();
        dialog
            .title(title)
            .confirm()
            .width(px(420.))
            .footer(dialog_footer(
                locale::text("dialog.cancel"),
                locale::text("dialog.create"),
                ButtonVariant::Primary,
            ))
            .child(
                div()
                    .id("name-dialog")
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .on_action(|_: &Escape, window, cx| {
                        cx.stop_propagation();
                        window.close_dialog(cx);
                    })
                    .child(Input::new(&input).w_full())
                    .when_some(message, |column, message| {
                        column.child(div().text_base().text_color(danger).child(message))
                    }),
            )
            .on_ok(move |_event, window, cx| {
                let text = input_for_ok.read(cx).value().to_string();
                view.update(cx, |root, cx| {
                    let Some(pane) = root.pane.as_mut() else {
                        return true;
                    };
                    match pane.apply_name(action.clone(), &text, window, cx) {
                        Ok(()) => {
                            cx.notify();
                            true
                        }
                        Err(err) => {
                            *error_for_ok.borrow_mut() = Some(err);
                            cx.notify();
                            false
                        }
                    }
                })
                .unwrap_or(true)
            })
    });
}

pub(super) fn open_delete_dialog(
    title: &'static str,
    message: String,
    action: ConfirmAction,
    window: &mut Window,
    cx: &mut Context<Root>,
) {
    let view = cx.weak_entity();
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let action = action.clone();
        let view = view.clone();
        dialog
            .title(title)
            .description(message.clone())
            .confirm()
            .footer(dialog_footer(
                locale::text("dialog.cancel"),
                locale::text("dialog.delete"),
                ButtonVariant::Danger,
            ))
            .on_ok(move |_event, window, cx| {
                view.update(cx, |root, cx| {
                    let Some(pane) = root.pane.as_mut() else {
                        return;
                    };
                    if let Err(err) = pane.apply_confirm(action.clone(), window, cx) {
                        pane.notice = Some(err);
                    }
                })
                .ok();
                true
            })
    });
}

/// The kit dialog buttons use the default cursor. These buttons use the pointer.
pub(super) fn dialog_footer(
    cancel: &'static str,
    ok: &'static str,
    ok_variant: ButtonVariant,
) -> impl IntoElement {
    DialogFooter::new()
        .child(
            Button::new("cancel")
                .label(cancel)
                .cursor_pointer()
                .on_click(|_: &ClickEvent, window, cx| {
                    window.dispatch_action(Box::new(Cancel), cx);
                }),
        )
        .child(
            Button::new("ok")
                .label(ok)
                .with_variant(ok_variant)
                .cursor_pointer()
                .on_click(|_: &ClickEvent, window, cx| {
                    window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
                }),
        )
}

pub(super) fn child_name(parent: &FolderId, name: &str) -> String {
    if parent.is_root() {
        name.to_string()
    } else {
        format!("{}/{name}", parent.as_str())
    }
}
