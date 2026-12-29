//! Settings and model actions for the open vault.

use super::*;

mod model;
mod show_choose;

pub(super) fn model_input(
    window: &mut Window,
    cx: &mut Context<Root>,
    value: &str,
    placeholder: &str,
    masked: bool,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
            .masked(masked)
    })
}

pub(super) fn watch_model(
    input: &Entity<InputState>,
    field: ModelField,
    cx: &mut Context<Root>,
) -> Subscription {
    cx.subscribe(input, move |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change)
            && let Some(pane) = this.pane.as_mut()
        {
            pane.apply_model_field(field, cx);
            cx.notify();
        }
    })
}

pub(super) fn saved_microphone(name: Option<String>) -> Option<String> {
    name.filter(|value| !value.trim().is_empty())
}

pub(super) fn note_view_from(choice: NoteViewChoice) -> NoteView {
    match choice {
        NoteViewChoice::Preview => NoteView::Preview,
        NoteViewChoice::Source => NoteView::Source,
    }
}

pub(super) fn note_view_choice(view: NoteView) -> NoteViewChoice {
    match view {
        NoteView::Preview => NoteViewChoice::Preview,
        NoteView::Source => NoteViewChoice::Source,
    }
}
