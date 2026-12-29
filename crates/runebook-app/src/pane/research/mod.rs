//! Research wizard and the sidebar cards for a running investigation.

use std::time::{Duration, Instant};

use gpui_kit::component::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Escape, Input, InputState};
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Context, Entity, SharedString, Window, div, px};
use runebook::{NoteId, NoteKind, decode_note, encode_note};
#[cfg(test)]
use runebook_research::ResearchNode;
use runebook_research::{
    InvestigateEnd, Investigation, ResearchError, chat_options, clarifying_questions,
    parse_research_body, questions_from_reply, research_note_body, runtime, store_block,
    store_plan, unique_research_id,
};
use superglue::cancel::CancellationToken;

use super::EditorPane;
use crate::locale;
use crate::{Root, on_root};

mod card;
mod report_row;
mod research_submit;

#[cfg(test)]
use card::{card_phase, redact_research};
pub(super) use report_row::{cards, report};

struct QuestionField {
    prompt: String,
    answer: Entity<InputState>,
}

struct Wizard {
    query: Entity<InputState>,
    asked: String,
    questions: Vec<QuestionField>,
}

struct Job {
    run: Investigation,
    started: Option<Instant>,
    running: bool,
}

pub(super) struct ResearchDesk {
    wizard: Option<Wizard>,
    asking: bool,
    epoch: u64,
    jobs: Vec<Job>,
}

impl ResearchDesk {
    pub(super) fn new() -> Self {
        Self {
            wizard: None,
            asking: false,
            epoch: 0,
            jobs: Vec::new(),
        }
    }

    pub(super) fn wizard_open(&self) -> bool {
        self.wizard.is_some()
    }
}

pub(super) fn wizard(
    pane: &EditorPane,
    view: gpui_kit::WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let Some(wizard) = &pane.research.wizard else {
        return div().into_any_element();
    };
    let muted = cx.theme().muted_foreground;
    let asking = pane.research.asking;
    let questions = !wizard.questions.is_empty();
    let query = wizard.query.clone();
    let asked = wizard.asked.clone();
    let fields: Vec<_> = wizard
        .questions
        .iter()
        .enumerate()
        .map(|(index, question)| question_field(index, question).into_any_element())
        .collect();
    let background = cx.theme().background;
    let foreground = cx.theme().foreground;
    div()
        .id("research-wizard")
        .on_action(on_root(&view, |this, _: &Escape, _, cx| {
            cx.stop_propagation();
            if let Some(pane) = this.pane.as_mut() {
                pane.cancel_research_wizard();
            }
            cx.notify();
        }))
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_y_scroll()
        .bg(background)
        .text_color(foreground)
        .p_4()
        .child(
            div()
                .w_full()
                .max_w(px(560.))
                .flex()
                .flex_col()
                .gap_3()
                .child(locale::text("research.title"))
                .child(div().text_base().text_color(muted).child(if asking {
                    locale::text("research.preparing_questions")
                } else if questions {
                    locale::text("research.answer_then_start")
                } else {
                    locale::text("research.ask")
                }))
                .when(!questions, |column| {
                    column.child(Input::new(&query).w_full())
                })
                .when(questions, |column| column.child(asked))
                .children(fields)
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(if questions {
                            Button::new("research-start")
                                .small()
                                .cursor_pointer()
                                .label(locale::text("research.start"))
                                .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                                    if let Some(pane) = this.pane.as_mut() {
                                        pane.submit_research_answers(window, cx);
                                    }
                                    cx.notify();
                                }))
                                .into_any_element()
                        } else {
                            Button::new("research-continue")
                                .small()
                                .cursor_pointer()
                                .disabled(asking)
                                .label(if asking {
                                    locale::text("research.preparing")
                                } else {
                                    locale::text("research.continue")
                                })
                                .on_click(on_root(&view, |this, _: &ClickEvent, _, cx| {
                                    if let Some(pane) = this.pane.as_mut() {
                                        pane.submit_research_query(cx);
                                    }
                                    cx.notify();
                                }))
                                .into_any_element()
                        })
                        .child(
                            Button::new("research-cancel")
                                .ghost()
                                .small()
                                .cursor_pointer()
                                .label(locale::text("research.cancel"))
                                .on_click(on_root(&view, |this, _: &ClickEvent, _, cx| {
                                    if let Some(pane) = this.pane.as_mut() {
                                        pane.cancel_research_wizard();
                                    }
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn question_field(index: usize, question: &QuestionField) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(question.prompt.clone())
        .child(
            Input::new(&question.answer)
                .id(SharedString::from(format!("research-answer-{index}")))
                .w_full(),
        )
}

#[cfg(test)]
mod tests;
