use super::*;

pub(super) fn research_card(
    job: &Job,
    muted: impl Into<gpui_kit::Hsla> + Clone,
    view: gpui_kit::WeakEntity<Root>,
    _cx: &App,
) -> impl IntoElement {
    let id = job.run.note().clone();
    let open_id = id.clone();
    let stop_id = id.clone();
    let name = job.run.note().name().to_string();
    let phase = card_phase(job);
    let time = if job.running {
        job.started
            .map(elapsed_text)
            .unwrap_or_else(|| "0:00".to_string())
    } else {
        locale::text("research.waiting").to_string()
    };
    let key = format!("research-{}", job.run.note());
    div()
        .id(SharedString::from(key.clone()))
        .w_full()
        .px_2()
        .py_1()
        .flex()
        .flex_col()
        .gap(px(2.))
        .cursor_pointer()
        .on_click(on_root(&view, move |this, _: &ClickEvent, window, cx| {
            if let Some(pane) = this.pane.as_mut() {
                pane.open_research_note(open_id.clone(), window, cx);
            }
            cx.notify();
        }))
        .child(name)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_base()
                .text_color(muted)
                .child(phase)
                .child(time)
                .child(
                    Button::new(SharedString::from(format!("stop-{key}")))
                        .ghost()
                        .small()
                        .cursor_pointer()
                        .label(locale::text("research.stop"))
                        .on_click(on_root(&view, move |this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            if let Some(pane) = this.pane.as_mut() {
                                pane.stop_research(&stop_id);
                            }
                            cx.notify();
                        })),
                ),
        )
}

pub(super) fn card_phase(job: &Job) -> String {
    if !job.running {
        return locale::text("research.waiting").to_string();
    }
    job.run.phase_label()
}

pub(super) fn elapsed_text(started: Instant) -> String {
    let secs = started.elapsed().as_secs();
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub(super) fn redact_research(text: String, saved: &[String]) -> String {
    let env = crate::models::env_secrets();
    let mut secrets: Vec<&str> = saved.iter().map(String::as_str).collect();
    secrets.extend(env.iter().map(String::as_str));
    let text = crate::models::redact_secrets(&text, secrets);
    let mut out = String::new();
    for word in text.split_whitespace() {
        if word.contains('/') || word.contains('\\') {
            out.push_str("[redacted]");
        } else {
            out.push_str(word);
        }
        out.push(' ');
    }
    let trimmed = out.trim();
    let mut short = String::new();
    for (index, ch) in trimmed.chars().enumerate() {
        if index == 180 {
            break;
        }
        short.push(ch);
    }
    if short.is_empty() {
        "The investigation stopped.".to_string()
    } else {
        short
    }
}
