//! Settings screen in the note area.
//!
//! Sections run Appearance, Notes, Capture, then Models.
//! Each row has a label, a sentence, and a control.
//! The label tooltip adds the fact the sentence leaves out.
//! A short control sits on the right. A long control sits under the sentence.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputContentType, InputState};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::select::{SearchableVec, Select, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Entity, WeakEntity, Window, div, px};

use super::{EditorPane, NoteView};
use crate::chrome::panel_header;
use crate::{Root, on_root};
use runebook::{AutosavePace, SpeechModel, TextSize};

use crate::locale;

mod group;
mod model;
mod setting_short;

use group::{autosave_group, locale_group, note_view_group, speech_group, text_size_group};
pub(super) use model::section;
use model::{SwitchCopy, microphone_field, models, theme_field};
pub(super) use setting_short::stacked_setting;
use setting_short::{short_setting, text_setting, toggle_row};

pub(super) fn panel(pane: &EditorPane, view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    let background = cx.theme().background;
    let foreground = cx.theme().foreground;
    div()
        .id("settings-panel")
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(background)
        .text_color(foreground)
        .child(header(view.clone(), border))
        .child(
            div()
                .id("settings-body")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .p_4()
                .child(
                    div().w_full().flex().justify_center().child(
                        div()
                            .w_full()
                            .max_w(px(520.))
                            .flex()
                            .flex_col()
                            .gap_6()
                            .child(appearance(pane, view.clone(), cx, muted, border))
                            .child(notes(pane, view.clone(), muted, border))
                            .child(capture(pane, view.clone(), cx, muted, border))
                            .child(models(pane, cx, muted, border))
                            .child(super::keys_page::section(pane, view, cx, muted, border)),
                    ),
                ),
        )
}

fn header(view: WeakEntity<Root>, border: impl Into<gpui_kit::Hsla>) -> impl IntoElement {
    panel_header(div().id("settings-header").px_2(), border.into())
        .child(div().px_2().child(locale::text("settings.title")))
        .child(div().flex_1())
        .child(
            Button::new("settings-done")
                .ghost()
                .small()
                .cursor_pointer()
                .label(locale::text("settings.done"))
                .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                    if let Some(pane) = this.pane.as_mut() {
                        pane.toggle_settings(window, cx);
                    }
                    cx.notify();
                })),
        )
}

fn appearance(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    cx: &App,
    muted: impl Into<gpui_kit::Hsla> + Clone,
    border: impl Into<gpui_kit::Hsla>,
) -> impl IntoElement {
    let muted = muted.into();
    section(
        locale::text("settings.appearance"),
        locale::text("settings.appearance.desc"),
        muted,
        border,
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(stacked_setting(
                "theme-label",
                locale::text("settings.theme"),
                locale::text("settings.theme.desc"),
                locale::text("settings.theme.tip"),
                muted,
                theme_field(pane, cx),
            ))
            .child(short_setting(
                "text-size-label",
                locale::text("settings.text_size"),
                locale::text("settings.text_size.desc"),
                locale::text("settings.text_size.tip"),
                muted,
                text_size_group(pane, view.clone(), locale::text("settings.text_size.tip")),
            ))
            .child(short_setting(
                "ui-language-label",
                locale::text("settings.ui_language"),
                locale::text("settings.ui_language.desc"),
                locale::text("settings.ui_language.tip"),
                muted,
                locale_group(pane, view, locale::text("settings.ui_language.tip")),
            )),
    )
}

fn notes(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    muted: impl Into<gpui_kit::Hsla> + Clone,
    border: impl Into<gpui_kit::Hsla>,
) -> impl IntoElement {
    let muted = muted.into();
    section(
        locale::text("settings.notes"),
        locale::text("settings.notes.desc"),
        muted,
        border,
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(short_setting(
                "note-view-label",
                locale::text("settings.note_view"),
                locale::text("settings.note_view.desc"),
                locale::text("settings.note_view.tip"),
                muted,
                note_view_group(pane, view.clone(), locale::text("settings.note_view.tip")),
            ))
            .child(toggle_row(
                SwitchCopy {
                    id: "line-numbers",
                    label_id: "line-numbers-label",
                    label: locale::text("settings.line_numbers"),
                    sentence: locale::text("settings.line_numbers.desc"),
                    tip: locale::text("settings.line_numbers.tip"),
                },
                pane.line_numbers,
                muted,
                {
                    let view = view.clone();
                    move |checked, window, app| {
                        let on = *checked;
                        view.update(app, |root, cx| {
                            if let Some(pane) = root.pane.as_mut() {
                                pane.choose_line_numbers(on, window, cx);
                            }
                            cx.notify();
                        })
                        .ok();
                    }
                },
            ))
            .child(toggle_row(
                SwitchCopy {
                    id: "soft-wrap",
                    label_id: "soft-wrap-label",
                    label: locale::text("settings.wrap"),
                    sentence: locale::text("settings.wrap.desc"),
                    tip: locale::text("settings.wrap.tip"),
                },
                pane.soft_wrap,
                muted,
                {
                    let view = view.clone();
                    move |checked, window, app| {
                        let on = *checked;
                        view.update(app, |root, cx| {
                            if let Some(pane) = root.pane.as_mut() {
                                pane.choose_soft_wrap(on, window, cx);
                            }
                            cx.notify();
                        })
                        .ok();
                    }
                },
            ))
            .child(stacked_setting(
                "autosave-label",
                locale::text("settings.autosave"),
                locale::text("settings.autosave.desc"),
                locale::text("settings.autosave.tip"),
                muted,
                autosave_group(pane, view.clone(), locale::text("settings.autosave.tip")),
            ))
            .child(toggle_row(
                SwitchCopy {
                    id: "reopen-note",
                    label_id: "reopen-label",
                    label: locale::text("settings.reopen"),
                    sentence: locale::text("settings.reopen.desc"),
                    tip: locale::text("settings.reopen.tip"),
                },
                pane.reopen_last_note,
                muted,
                move |checked, _, app| {
                    let on = *checked;
                    view.update(app, |root, cx| {
                        if let Some(pane) = root.pane.as_mut() {
                            pane.choose_reopen_last_note(on);
                        }
                        cx.notify();
                    })
                    .ok();
                },
            )),
    )
}

fn capture(
    pane: &EditorPane,
    view: WeakEntity<Root>,
    cx: &App,
    muted: impl Into<gpui_kit::Hsla> + Clone,
    border: impl Into<gpui_kit::Hsla>,
) -> impl IntoElement {
    let muted = muted.into();
    section(
        locale::text("settings.capture"),
        locale::text("settings.capture.desc"),
        muted,
        border,
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(stacked_setting(
                "microphone-label",
                locale::text("settings.microphone"),
                locale::text("settings.microphone.desc"),
                locale::text("settings.microphone.tip"),
                muted,
                microphone_field(pane, cx),
            ))
            .child(short_setting(
                "speech-model-label",
                locale::text("settings.speech_model"),
                locale::text("settings.speech_model.desc"),
                locale::text("settings.speech_model.tip"),
                muted,
                speech_group(
                    pane,
                    view.clone(),
                    locale::text("settings.speech_model.tip"),
                ),
            ))
            .child(stacked_setting(
                "speech-language-label",
                locale::text("settings.speech_language"),
                locale::text("settings.speech_language.desc"),
                locale::text("settings.speech_language.tip"),
                muted,
                text_setting(&pane.model_inputs.speech_language),
            ))
            .child(stacked_setting(
                "hidock-model-label",
                locale::text("settings.hidock_model"),
                locale::text("settings.hidock_model.desc"),
                locale::text("settings.hidock_model.tip"),
                muted,
                text_setting(&pane.model_inputs.hidock_model),
            ))
            .child(short_setting(
                "hidock-sync-label",
                locale::text("settings.hidock_sync"),
                locale::text("settings.hidock_sync.desc"),
                locale::text("settings.hidock_sync.tip"),
                muted,
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(pane.hidock_syncing, |row| row.child(Spinner::new().small()))
                    .child(
                        Button::new("hidock-sync")
                            .outline()
                            .small()
                            .cursor_pointer()
                            .label(locale::text("settings.hidock_sync.button"))
                            .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                                this.sync_hidock(window, cx);
                            })),
                    ),
            ))
            .child(toggle_row(
                SwitchCopy {
                    id: "start-muted",
                    label_id: "start-muted-label",
                    label: locale::text("settings.start_muted"),
                    sentence: locale::text("settings.start_muted.desc"),
                    tip: locale::text("settings.start_muted.tip"),
                },
                pane.start_muted,
                muted,
                move |checked, _, app| {
                    let on = *checked;
                    view.update(app, |root, cx| {
                        if let Some(pane) = root.pane.as_mut() {
                            pane.choose_start_muted(on);
                        }
                        cx.notify();
                    })
                    .ok();
                },
            )),
    )
}
