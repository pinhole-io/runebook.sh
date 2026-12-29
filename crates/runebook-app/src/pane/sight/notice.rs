use super::*;

pub(super) fn audio_notices(audio: &HeldAudio) -> Vec<String> {
    match audio {
        HeldAudio::Clip(_) => Vec::new(),
        HeldAudio::Empty => vec![locale::text("notice.no_speech").to_string()],
        HeldAudio::Failed(text) => vec![text.clone()],
        HeldAudio::Skipped(SkippedVoice::NoKey) => {
            vec![locale::text("notice.sight_no_groq").to_string()]
        }
        HeldAudio::Skipped(SkippedVoice::Failed) => {
            vec![locale::text("notice.sight_no_mic").to_string()]
        }
    }
}

pub(super) fn speech_notices(speech: &SpeechEnd) -> Vec<String> {
    match speech {
        SpeechEnd::Text {
            truncated: true, ..
        } => vec![locale::text("notice.recording_short").to_string()],
        SpeechEnd::Text { .. } => Vec::new(),
        SpeechEnd::Empty => vec![locale::text("notice.no_speech").to_string()],
        SpeechEnd::Failed(text) => vec![text.clone()],
    }
}

pub(super) fn speech_section(speech: &SpeechEnd) -> Option<String> {
    match speech {
        SpeechEnd::Text { text, .. } => section("sight.speech", text),
        _ => None,
    }
}

pub(super) fn review_block(timeline: &str, summary: &str) -> String {
    let mut parts = Vec::new();
    if let Some(block) = section("sight.timeline", timeline) {
        parts.push(block);
    }
    if let Some(block) = section("sight.summary", summary) {
        parts.push(block);
    }
    parts.join("\n\n")
}

pub(super) fn section(heading: &'static str, body: &str) -> Option<String> {
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    Some(format!("## {}\n\n{body}", locale::text(heading)))
}

pub(super) fn short_notice() -> String {
    let minutes = (playback::REVIEW_SECONDS / 60).to_string();
    locale::format("notice.review_short", &[("minutes", &minutes)])
}

pub(super) fn push_review_notices(pane: &EditorPane, notices: &mut Vec<String>, end: &ReviewEnd) {
    match end {
        ReviewEnd::NoKey => notices.push(pane.archivist_key_message().to_string()),
        ReviewEnd::NoFrames => notices.push(locale::text("notice.review_failed").to_string()),
        ReviewEnd::Done(review) => {
            if let Some(err) = &review.error {
                notices.push(err.clone());
            } else if review.timeline.trim().is_empty() && review.summary.trim().is_empty() {
                notices.push(locale::text("notice.review_failed").to_string());
            }
        }
    }
}

pub(super) fn idle(pane: &mut EditorPane, notices: &[String]) {
    pane.capture = Capture::Idle;
    pane.recording_note = None;
    apply_notices(pane, notices);
}

pub(super) fn apply_notices(pane: &mut EditorPane, notices: &[String]) {
    let mut unique = Vec::new();
    for notice in notices {
        let notice = pane.redact_notice(notice.trim());
        if notice.is_empty() || unique.iter().any(|item: &String| item == &notice) {
            continue;
        }
        unique.push(notice);
    }
    pane.notice = if unique.is_empty() {
        None
    } else {
        Some(unique.join(locale::text("status.join")))
    };
}

pub(super) fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("runebook-sight")
            .enable_all()
            .build()
            .expect("sight runtime")
    })
}

pub(super) async fn describe(
    access: ModelAccess,
    frames: Vec<Vec<u8>>,
    transcript: String,
) -> FrameReview {
    let client = match review_client(&access) {
        Ok(client) => client,
        Err(err) => {
            return FrameReview {
                timeline: String::new(),
                summary: String::new(),
                error: Some(err),
            };
        }
    };
    let mut lines = Vec::new();
    let mut error = None;
    for range in batch_ranges(frames.len()) {
        let start = range.start as u32;
        let message = frames_message(&frames[range], start);
        match ask(&client, message, &access).await {
            Ok(text) if !text.is_empty() => lines.push(text),
            Ok(_) => {}
            Err(err) => {
                error = Some(err);
                break;
            }
        }
    }
    let timeline = lines.join("\n");
    let summary = if timeline.is_empty() {
        String::new()
    } else {
        let message = ChatMessage::text("user", summary_prompt(&transcript, &timeline));
        match ask(&client, message, &access).await {
            Ok(text) => text,
            Err(err) => {
                if error.is_none() {
                    error = Some(err);
                }
                String::new()
            }
        }
    };
    FrameReview {
        timeline,
        summary,
        error,
    }
}

pub(super) fn review_client(access: &ModelAccess) -> Result<Client, String> {
    let plan = runebook_agent::key_plan(
        &access.model,
        &access.groq_key,
        &access.openai_key,
        &access.openai_base_url,
    )
    .map_err(|_| crate::archivist::missing_model_key(&access.model).to_string())?;
    let mut builder = Client::builder()
        .api_key(plan.primary.clone())
        .base_url(plan.base.clone())
        .model(access.model.clone())
        .system_prompt(REVIEW_PROMPT)
        .max_tool_rounds(1)
        .reasoning_effort("low")
        .timeout(Duration::from_secs(120));
    if let Some(groq) = plan.groq.as_deref() {
        builder = builder.api_key_for(ProviderId::Groq, groq);
    }
    if let Some(openai) = plan.openai.as_deref() {
        builder = builder
            .api_key_for(plan.openai_provider, openai)
            .base_url_for(plan.openai_provider, plan.base.clone());
    }
    builder
        .build()
        .map_err(|err| redact_model(err.to_string(), access))
}

pub(super) async fn ask(
    client: &Client,
    message: ChatMessage,
    access: &ModelAccess,
) -> Result<String, String> {
    let outcome = client
        .complete_messages(vec![message], CallOptions::default())
        .await
        .map_err(|err| redact_model(err.to_string(), access))?;
    Ok(bounded_reply(&outcome.content.unwrap_or_default()))
}

pub(super) fn frames_message(frames: &[Vec<u8>], start: u32) -> ChatMessage {
    let first = second_label(start);
    let count = frames.len();
    let prompt = format!(
        "These frames are one second apart. The first frame is at {first}. There are {count} frames.\n\
         Write one Markdown list item for each frame.\n\
         Start each item with the timestamp, like `- {first}`.\n\
         Use one sentence for each item.\n\
         Describe only what is visible."
    );
    let mut parts = vec![ContentPart::Text { text: prompt }];
    for (offset, jpeg) in frames.iter().enumerate() {
        let label = second_label(start + offset as u32);
        parts.push(ContentPart::Text {
            text: format!("Frame at {label}."),
        });
        parts.push(ContentPart::ImageUrl {
            image_url: ImageUrl {
                url: superglue::images::image_data_url(jpeg, "image/jpeg"),
                detail: None,
            },
        });
    }
    ChatMessage {
        role: "user".to_string(),
        content: Some(MessageContent::Parts(parts)),
        ..ChatMessage::default()
    }
}

pub(super) fn summary_prompt(transcript: &str, timeline: &str) -> String {
    let speech = if transcript.trim().is_empty() {
        "No speech.".to_string()
    } else {
        clip_chars(transcript.trim(), SPEECH_LIMIT)
    };
    let timeline = clip_chars(timeline.trim(), REPLY_LIMIT * 8);
    format!(
        "Write one short paragraph about this screen recording.\n\
         Use the speech and the timeline.\n\
         Do not add events that are not in them.\n\n\
         Speech:\n{speech}\n\n\
         Timeline:\n{timeline}"
    )
}

pub(super) fn batch_ranges(count: usize) -> Vec<std::ops::Range<usize>> {
    let size = runebook_agent::MAX_FILES.max(1);
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < count {
        let end = (start + size).min(count);
        ranges.push(start..end);
        start = end;
    }
    ranges
}

pub(super) fn second_label(second: u32) -> String {
    if second >= 3_600 {
        let hours = second / 3_600;
        let minutes = (second % 3_600) / 60;
        let secs = second % 60;
        return format!("{hours}:{minutes:02}:{secs:02}");
    }
    format!("{}:{:02}", second / 60, second % 60)
}

pub(super) fn bounded_reply(text: &str) -> String {
    clip_chars(text.trim(), REPLY_LIMIT)
}

pub(super) fn clip_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let end = text
        .char_indices()
        .nth(limit)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    text[..end].trim_end().to_string()
}

pub(super) fn redact_model(text: String, access: &ModelAccess) -> String {
    let mut secrets = crate::models::env_secrets();
    for key in [&access.groq_key, &access.openai_key] {
        let key = key.trim();
        if !key.is_empty() {
            secrets.push(key.to_string());
        }
    }
    let text = crate::models::redact_secrets(&text, secrets.iter().map(String::as_str));
    clip_chars(&text, 400)
}
