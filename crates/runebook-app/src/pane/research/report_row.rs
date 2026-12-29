use super::card::{card_phase, elapsed_text, research_card};
use super::*;

pub(in super::super) fn report(
    pane: &EditorPane,
    view: gpui_kit::WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let parsed = parse_research_body(&pane.latest);
    let border = cx.theme().border;
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    let fill = cx.theme().sidebar_accent;
    let fill_text = cx.theme().sidebar_accent_foreground;
    let job = pane
        .research
        .jobs
        .iter()
        .find(|job| pane.open_note.as_ref() == Some(job.run.note()));
    let images = pane
        .open_note
        .as_ref()
        .map(|note| crate::markdown_view::ImageRoots {
            vault: pane.vault.clone(),
            note: note.clone(),
        });
    let plan_images = images.clone();
    let plan_view = view.clone();
    let show_query = !parsed.query.is_empty();
    let query = parsed.query;
    let show_answers = !parsed.answers.is_empty();
    let answers = parsed.answers;
    let show_plan = !parsed.plan.is_empty();
    let plan = parsed.plan;
    let show_error = !parsed.error.is_empty();
    let error = parsed.error;
    let findings = parsed.findings;
    let show_findings = !findings.is_empty();
    div()
        .id("research-report")
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_y_scroll()
        .p_3()
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_3()
                .when_some(job, |column, job| {
                    let phase = card_phase(job);
                    let time = if job.running {
                        job.started
                            .map(elapsed_text)
                            .unwrap_or_else(|| "0:00".to_string())
                    } else {
                        locale::text("research.waiting").to_string()
                    };
                    column.child(
                        div()
                            .w_full()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(border)
                            .flex()
                            .gap_2()
                            .text_base()
                            .child(phase)
                            .child(time),
                    )
                })
                .when(show_query, |column| {
                    column.child(report_block(
                        locale::text("research.query"),
                        border,
                        muted,
                        div()
                            .w_full()
                            .min_w(px(0.0))
                            .text_base()
                            .whitespace_normal()
                            .child(query),
                    ))
                })
                .when(show_answers, |column| {
                    column.child(report_block(
                        locale::text("research.answers"),
                        border,
                        muted,
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .children(answers.into_iter().map(|(question, answer)| {
                                answer_row(question, answer, fill, fill_text).into_any_element()
                            })),
                    ))
                })
                .when(show_plan, |column| {
                    column.child(report_block(
                        locale::text("research.plan"),
                        border,
                        muted,
                        crate::markdown_view::view("research-plan", plan, plan_images, false, cx)
                            .w_full()
                            .selectable(false)
                            .on_link_click(move |url, _, window, cx| {
                                let url = url.to_string();
                                plan_view
                                    .update(cx, |this, cx| {
                                        this.follow_link(&url, window, cx);
                                    })
                                    .ok();
                            }),
                    ))
                })
                .when(show_error, |column| {
                    column.child(
                        div()
                            .w_full()
                            .min_w(px(0.0))
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(danger)
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(danger)
                                    .child(locale::text("research.stopped")),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .whitespace_normal()
                                    .text_color(danger)
                                    .child(error),
                            ),
                    )
                })
                .when(show_findings, |column| {
                    column.child(
                        div()
                            .w_full()
                            .pt_4()
                            .border_t_1()
                            .border_color(border)
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(div().text_base().child(locale::text("research.findings")))
                            .child(
                                crate::markdown_view::view(
                                    "research-findings",
                                    findings,
                                    images,
                                    false,
                                    cx,
                                )
                                .w_full()
                                .selectable(false)
                                .on_link_click(
                                    move |url, _, window, cx| {
                                        let url = url.to_string();
                                        view.update(cx, |this, cx| {
                                            this.follow_link(&url, window, cx);
                                        })
                                        .ok();
                                    },
                                ),
                            ),
                    )
                }),
        )
}

pub(super) fn report_block(
    label: &'static str,
    border: impl Into<gpui_kit::Hsla>,
    muted: impl Into<gpui_kit::Hsla>,
    body: impl IntoElement,
) -> impl IntoElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(border)
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_base().text_color(muted).child(label))
        .child(body)
}

pub(super) fn answer_row(
    question: String,
    answer: String,
    fill: gpui_kit::Hsla,
    text: gpui_kit::Hsla,
) -> impl IntoElement {
    let answer_color = text;
    div()
        .w_full()
        .min_w(px(0.0))
        .p_3()
        .rounded_md()
        .bg(fill)
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .whitespace_normal()
                .text_color(text)
                .child(question),
        )
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .whitespace_normal()
                .text_base()
                .text_color(answer_color)
                .child(answer),
        )
}

pub(in super::super) fn cards(
    pane: &EditorPane,
    view: gpui_kit::WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let border = cx.theme().sidebar_border;
    let muted = cx.theme().muted_foreground;
    div()
        .w_full()
        .flex_shrink_0()
        .when(!pane.research.jobs.is_empty(), |row| {
            row.border_t_1().border_color(border)
        })
        .children(
            pane.research
                .jobs
                .iter()
                .map(|job| research_card(job, muted, view.clone(), cx)),
        )
}
