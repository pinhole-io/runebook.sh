use super::*;

pub(super) fn locale_group(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    tip: &'static str,
) -> RadioGroup {
    let choices = locale::choices();
    let selected = choices.iter().position(|choice| choice.code == pane.locale);
    RadioGroup::horizontal("ui-locale")
        .selected_index(selected)
        .children(choices.into_iter().map(|choice| {
            Radio::new(choice.code)
                .label(choice.name)
                .cursor_pointer()
                .tooltip(tip)
        }))
        .on_change(move |index, window, app| {
            let Some(code) = locale::choices().get(*index).map(|choice| choice.code) else {
                return;
            };
            view.update(app, |root, cx| {
                if let Some(pane) = root.pane.as_mut() {
                    pane.choose_locale(code, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
}

pub(super) fn text_size_group(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    tip: &'static str,
) -> RadioGroup {
    let selected = match pane.text_size {
        TextSize::Small => 0,
        TextSize::Medium => 1,
        TextSize::Large => 2,
    };
    RadioGroup::horizontal("text-size")
        .selected_index(Some(selected))
        .child(
            Radio::new("text-small")
                .label(locale::text("settings.text.small"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .child(
            Radio::new("text-medium")
                .label(locale::text("settings.text.medium"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .child(
            Radio::new("text-large")
                .label(locale::text("settings.text.large"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .on_change(move |index, _, app| {
            let size = match *index {
                0 => TextSize::Small,
                1 => TextSize::Medium,
                2 => TextSize::Large,
                _ => return,
            };
            view.update(app, |root, cx| {
                if let Some(pane) = root.pane.as_mut() {
                    pane.choose_text_size(size);
                }
                cx.notify();
            })
            .ok();
            crate::theme::apply_text_size(size, app);
        })
}

pub(super) fn note_view_group(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    tip: &'static str,
) -> RadioGroup {
    let selected = match pane.default_note_view {
        NoteView::Preview => 0,
        NoteView::Source => 1,
    };
    RadioGroup::horizontal("note-view")
        .selected_index(Some(selected))
        .child(
            Radio::new("view-preview")
                .label(locale::text("settings.view.preview"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .child(
            Radio::new("view-source")
                .label(locale::text("settings.view.source"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .on_change(move |index, window, app| {
            let next = match *index {
                0 => NoteView::Preview,
                1 => NoteView::Source,
                _ => return,
            };
            view.update(app, |root, cx| {
                if let Some(pane) = root.pane.as_mut() {
                    pane.choose_note_view(next, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
}

pub(super) fn autosave_group(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    tip: &'static str,
) -> RadioGroup {
    let selected = match pane.autosave {
        AutosavePace::Fast => 0,
        AutosavePace::Normal => 1,
        AutosavePace::Slow => 2,
        AutosavePace::Manual => 3,
    };
    RadioGroup::vertical("autosave")
        .selected_index(Some(selected))
        .child(
            Radio::new("save-fast")
                .label(locale::text("settings.autosave.fast"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .child(
            Radio::new("save-normal")
                .label(locale::text("settings.autosave.normal"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .child(
            Radio::new("save-slow")
                .label(locale::text("settings.autosave.slow"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .child(
            Radio::new("save-manual")
                .label(locale::text("settings.autosave.manual"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .on_change(move |index, _, app| {
            let pace = match *index {
                0 => AutosavePace::Fast,
                1 => AutosavePace::Normal,
                2 => AutosavePace::Slow,
                3 => AutosavePace::Manual,
                _ => return,
            };
            view.update(app, |root, cx| {
                if let Some(pane) = root.pane.as_mut() {
                    pane.choose_autosave(pace);
                }
                cx.notify();
            })
            .ok();
        })
}

pub(super) fn speech_group(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    tip: &'static str,
) -> RadioGroup {
    let selected = match pane.speech_model {
        SpeechModel::Fast => 0,
        SpeechModel::Accurate => 1,
    };
    RadioGroup::horizontal("speech-model")
        .selected_index(Some(selected))
        .child(
            Radio::new("speech-fast")
                .label(locale::text("settings.speech_fast"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .child(
            Radio::new("speech-accurate")
                .label(locale::text("settings.speech_accurate"))
                .cursor_pointer()
                .tooltip(tip),
        )
        .on_change(move |index, _, app| {
            let model = match *index {
                0 => SpeechModel::Fast,
                1 => SpeechModel::Accurate,
                _ => return,
            };
            view.update(app, |root, cx| {
                if let Some(pane) = root.pane.as_mut() {
                    pane.choose_speech_model(model);
                }
                cx.notify();
            })
            .ok();
        })
}
