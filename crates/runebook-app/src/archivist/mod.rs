//! Archivist chat. Superglue runs the tool loop. The vault crate writes the files.

mod column;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use gpui_kit::component::input::TextareaState;
use gpui_kit::{AppContext, Context, Entity, ScrollHandle, SharedString, Window};
use runebook::Vault;
use superglue::openai::ChatMessage;
use superglue::providers::{ProviderId, parse_model_ref};
use superglue::{CallOptions, Client, ClientConversation};

pub(crate) use column::column;
pub(crate) use runebook_agent::{VaultChange, has_model_key};

use crate::Root;
use crate::locale;

mod finish;
mod held_file;

/// Parked files for one Archivist send.
pub(crate) struct FileLaunch {
    /// Instruction built from the parked rows.
    pub(crate) instruction: String,
    /// Draft text from the column.
    pub(crate) draft: String,
    /// Parked note rows. Each pair is a note id and its source.
    pub(crate) held: Vec<(String, String)>,
    /// Parked file paths.
    pub(crate) paths: Vec<PathBuf>,
}

/// A file read that the pane should send.
pub(crate) struct AcceptedRead<'a> {
    /// Text shown in the transcript.
    pub(crate) display: String,
    /// Message sent to the model.
    pub(crate) message: ChatMessage,
    /// Parked note rows that were sent.
    pub(crate) held: &'a [(String, String)],
    /// Parked file paths that were sent.
    pub(crate) paths: &'a [PathBuf],
    /// Draft that was sent.
    pub(crate) draft: &'a str,
}

/// Notice when the Archivist model has no key.
pub(crate) fn missing_model_key(model: &str) -> &'static str {
    if parse_model_ref(model).provider == ProviderId::Groq {
        locale::text("capture.groq_key")
    } else {
        locale::text("capture.openai_key")
    }
}

/// Keys, model, and tool-round cap for one Archivist session.
///
/// `groq_key` is only the Groq provider key. `openai_key` is the
/// OpenAI-compatible key. An empty string means that key is unset.
pub(crate) struct ModelAccess {
    pub(crate) groq_key: String,
    pub(crate) openai_key: String,
    pub(crate) openai_base_url: String,
    pub(crate) model: String,
    pub(crate) tool_rounds: u32,
}

enum Line {
    User(String),
    Archivist {
        thinking: SharedString,
        body: SharedString,
    },
    Error(String),
}

/// Markdown source kept as one allocation so the text view can parse it once.
#[derive(Clone, Default)]
struct RenderedMarkdown {
    thinking: SharedString,
    body: SharedString,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct LiveText {
    thinking: String,
    body: String,
}

struct Session {
    conversation: ClientConversation,
    changes: Arc<Mutex<Vec<VaultChange>>>,
}

pub(crate) struct Turn {
    session: Option<Session>,
    thinking: String,
    body: String,
    error: Option<String>,
    changes: Vec<VaultChange>,
}

impl Turn {
    /// A turn whose task ended before it could return a session.
    fn stopped() -> Self {
        Self {
            session: None,
            thinking: String::new(),
            body: String::new(),
            error: Some(locale::text("archivist.stopped").to_string()),
            changes: Vec::new(),
        }
    }
}

/// Transcript and the superglue session for one vault.
pub(crate) struct Panel {
    busy: bool,
    lines: Vec<Line>,
    live: LiveText,
    live_rendered: RenderedMarkdown,
    draft: Entity<TextareaState>,
    log_scroll: ScrollHandle,
    session: Option<Session>,
    drop_session: bool,
    /// Turn whose reply must not return to the transcript.
    discarded_turn: Option<u64>,
    turn: u64,
    /// Rows parked by Add to chat. The next send includes them.
    held: Vec<HeldRows>,
    /// Files parked by Add file. The next send includes them.
    files: Vec<runebook_agent::ParkedFile>,
    /// `true` while parked files are read, before the model turn starts.
    reading: bool,
}

/// Rows the user added to the chat and has not sent yet.
struct HeldRows {
    note_id: String,
    source: String,
    /// File name and line range shown in the column, such as `test.md · 100-200`.
    label: String,
}

impl Panel {
    /// Keep the latest text in view while the log is already at the bottom.
    fn follow_log(&self) {
        if log_follows(
            self.log_scroll.offset().y.as_f32(),
            self.log_scroll.max_offset().y.as_f32(),
        ) {
            self.log_scroll.scroll_to_bottom();
        }
    }
}

/// `true` when the viewport is at, or near, the bottom of the log.
fn log_follows(offset_y: f32, max_y: f32) -> bool {
    offset_y + max_y < 48.
}

fn live_snapshot(draft: &Mutex<LiveText>) -> LiveText {
    draft.lock().unwrap_or_else(|err| err.into_inner()).clone()
}

fn push_live(draft: &Mutex<LiveText>, thinking: bool, delta: String) {
    let mut live = draft.lock().unwrap_or_else(|err| err.into_inner());
    if thinking {
        live.thinking.push_str(&delta);
    } else {
        live.body.push_str(&delta);
    }
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .thread_name("runebook-archivist")
            .enable_all()
            .build()
            .expect("archivist runtime")
    })
}

async fn run_turn(
    session: Option<Session>,
    vault: Vault,
    message: ChatMessage,
    draft: Arc<Mutex<LiveText>>,
    access: ModelAccess,
) -> Turn {
    let mut session = match session {
        Some(session) => session,
        None => match open_session(vault, &access).await {
            Ok(session) => session,
            Err(err) => {
                return Turn {
                    session: None,
                    thinking: String::new(),
                    body: String::new(),
                    error: Some(err),
                    changes: Vec::new(),
                };
            }
        },
    };
    session.conversation.push_user_message(message);
    let sink = Arc::clone(&draft);
    let result = session
        .conversation
        .stream(
            CallOptions::default(),
            {
                let sink = Arc::clone(&sink);
                move |delta| push_live(&sink, false, delta)
            },
            {
                let sink = Arc::clone(&sink);
                move |delta| push_live(&sink, true, delta)
            },
        )
        .await;
    let changes = std::mem::take(
        &mut *session
            .changes
            .lock()
            .unwrap_or_else(|err| err.into_inner()),
    );
    let live = std::mem::take(&mut *draft.lock().unwrap_or_else(|err| err.into_inner()));
    let (body, error) = match result {
        Ok(outcome) => {
            let body = if live.body.is_empty() {
                outcome.content
            } else {
                live.body
            };
            (body, None)
        }
        Err(err) => (
            live.body,
            Some(redact(
                err.to_string(),
                &[&access.groq_key, &access.openai_key],
            )),
        ),
    };
    Turn {
        session: Some(session),
        thinking: live.thinking,
        body,
        error,
        changes,
    }
}

async fn open_session(vault: Vault, access: &ModelAccess) -> Result<Session, String> {
    let plan = runebook_agent::key_plan(
        &access.model,
        &access.groq_key,
        &access.openai_key,
        &access.openai_base_url,
    )
    .map_err(|_| missing_model_key(&access.model).to_string())?;
    let rounds = if access.tool_rounds < 1 {
        runebook::DEFAULT_TOOL_ROUNDS
    } else {
        access.tool_rounds
    };
    let prompt = runebook_agent::archivist_prompt(rounds);
    let mut builder = Client::builder()
        .api_key(plan.primary.clone())
        .base_url(plan.base.clone())
        .model(access.model.clone())
        .system_prompt(prompt)
        .max_tool_rounds(rounds)
        // Chat completions hide this summary: gpt-6-luna rejects tools unless effort is none.
        // The OpenAI turn uses the Responses stream, which keeps tools and returns the summary.
        .reasoning_effort("low");
    if let Some(groq) = plan.groq.as_deref() {
        builder = builder.api_key_for(ProviderId::Groq, groq);
    }
    if let Some(openai) = plan.openai.as_deref() {
        builder = builder
            .api_key_for(plan.openai_provider, openai)
            .base_url_for(plan.openai_provider, plan.base.clone());
    }
    let secrets = [
        access.groq_key.as_str(),
        access.openai_key.as_str(),
        plan.primary.as_str(),
    ];
    let client = builder
        .build()
        .map_err(|err| redact(err.to_string(), &secrets))?;
    let changes = Arc::new(Mutex::new(Vec::new()));
    runebook_agent::register(&client, vault, Arc::clone(&changes))
        .await
        .map_err(|err| redact(err, &secrets))?;
    Ok(Session {
        conversation: client.conversation(),
        changes,
    })
}

/// Window sentence for one parked-file failure.
fn attach_notice(err: &runebook_agent::AttachError) -> String {
    use runebook_agent::AttachError;
    match err {
        AttachError::MaxFiles => locale::text("archivist.max_files").to_string(),
        AttachError::Unsupported { name } => {
            locale::format("archivist.unsupported", &[("name", name)])
        }
        AttachError::Read { name } => locale::format("archivist.read_name", &[("name", name)]),
        AttachError::TooLarge { name } => locale::format("archivist.too_large", &[("name", name)]),
        AttachError::Empty { name } => locale::format("archivist.empty_file", &[("name", name)]),
        AttachError::NotUtf8 { name } => locale::format("archivist.not_utf8", &[("name", name)]),
        AttachError::Failed { name } => {
            locale::format("archivist.attach_failed", &[("name", name)])
        }
    }
}

fn redact(text: String, keys: &[&str]) -> String {
    let mut secrets = crate::models::env_secrets();
    for key in keys {
        let key = key.trim();
        if !key.is_empty() {
            secrets.push(key.to_string());
        }
    }
    let text = crate::models::redact_secrets(&text, secrets.iter().map(String::as_str));
    const MAX: usize = 400;
    if text.chars().count() <= MAX {
        return text;
    }
    let end = text
        .char_indices()
        .nth(MAX)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    format!("{}…", &text[..end])
}

#[cfg(test)]
mod tests;
