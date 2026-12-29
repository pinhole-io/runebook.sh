//! Vault workspace: file tree, source editor, markdown preview, and row selection.

mod chat;
mod disk;
mod edit;
mod keys_page;
mod kind_dialog;
mod names;
mod prefs;
mod preview;
mod record;
mod research;
mod rows;
mod settings;
mod sight;
mod tasks;
mod tree;
mod view;

use chat::*;
use disk::*;
use edit::*;
use prefs::*;
use record::*;

pub(crate) use disk::{present_scan, scan_vault};

pub(crate) use preview::queue_clips;
pub(crate) use tree::files;
pub(crate) use view::{note, status_bar};

use rows::{
    context_message, line_span, rewrite_message, selected_span, selection_label, split_rows,
    usable_selection,
};

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::dialog::{Cancel, Confirm, DialogFooter};
use gpui_kit::component::input::{EditorState, Input, InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme, IndexPath, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, Image, ImageFormat,
    PathPromptOptions, RenderImage, SharedString, Subscription, Window, div, px,
};
use runebook::{
    AppConfig, AutosavePace, Error, FolderId, NoteId, NoteKind, NoteViewChoice, SearchHit,
    SpeechModel, TaskDate, TextSize, Vault, VaultIndex, VaultStamp, VaultTree, decode_note,
    encode_note, toggle_task_line,
};

use crate::Root;
use crate::capture::{
    ScreenCapture, ScreenTarget, SpeechRequest, VoiceCapture, append_block, list_input_devices,
    list_record_sources, utc_stamp_now, voice_to_text, window_list_error,
};
use crate::locale;
use crate::models::{self, ModelSettings};
use crate::playback::{self, ClipKind};
use crate::save_setting;

mod clip;
mod offer;
mod poster_playback;

#[derive(Clone, PartialEq, Eq)]
enum TreeSelection {
    None,
    Note(NoteId),
    Folder(FolderId),
}

/// Which note surface is on screen. A new window starts on the preview.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NoteView {
    Preview,
    Source,
}

enum Prompt {
    Rename {
        input: Entity<InputState>,
        action: NameAction,
    },
}

#[derive(Clone)]
enum NameAction {
    CreateNote(NoteKind),
    CreateFolder,
    RenameNote(NoteId),
    RenameFolder(FolderId),
}

#[derive(Clone)]
enum ConfirmAction {
    DeleteNote(NoteId),
    DeleteFolder(FolderId),
}

pub(super) struct EditorPane {
    vault: Vault,
    tree: VaultTree,
    index: VaultIndex,
    stamp: VaultStamp,
    open_note: Option<NoteId>,
    open_kind: NoteKind,
    tree_selection: TreeSelection,
    collapsed: HashSet<FolderId>,
    note_view: NoteView,
    default_note_view: NoteView,
    settings_open: bool,
    tasks_open: bool,
    tasks_show_done: bool,
    key_fields: Option<keys_page::KeyFields>,
    microphone: Option<String>,
    microphone_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    microphone_watch: Option<Subscription>,
    mic_load: u64,
    theme_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    theme_watch: Option<Subscription>,
    research_model_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    research_model_watch: Option<Subscription>,
    archivist_model_select: Option<Entity<SelectState<SearchableVec<String>>>>,
    archivist_model_watch: Option<Subscription>,
    model_load: u64,
    model_list_failed: bool,
    theme: String,
    locale: String,
    text_size: TextSize,
    line_numbers: bool,
    soft_wrap: bool,
    autosave: AutosavePace,
    start_muted: bool,
    speech_model: SpeechModel,
    speech_language: String,
    hidock_model: String,
    /// A HiDock import is in progress.
    pub(super) hidock_syncing: bool,
    /// Recording name shown while that import reads a file.
    pub(super) hidock_file: String,
    reopen_last_note: bool,
    remembered_note: Option<String>,
    models: ModelSettings,
    model_inputs: ModelInputs,
    _model_watch: Vec<Subscription>,
    editor: Entity<EditorState>,
    saved_text: String,
    latest: String,
    row_gesture: Option<rows::RowGesture>,
    row_rewrite: Option<Entity<InputState>>,
    /// The source editor's selection menu. It opens after the pointer or a key goes up.
    source_menu: bool,
    /// The pointer is down in the source editor, so the menu stays hidden until it goes up.
    source_pressing: bool,
    /// Focus for the preview, so Ctrl+C reaches the row selection.
    preview_focus: FocusHandle,
    dirty: bool,
    notice: Option<String>,
    playback: Option<playback::Playback>,
    playback_watch: u64,
    hold: Option<ClipHold>,
    media_muted: bool,
    seek_drag: bool,
    seek_preview: Option<(String, Duration)>,
    timings: HashMap<String, TimingState>,
    posters: HashMap<String, PosterState>,
    poster_epoch: u64,
    film: Option<Film>,
    loading: Option<String>,
    load_stop: Option<Arc<AtomicBool>>,
    picture_width: u32,
    capture: Capture,
    /// Note that owns the live voice or screen capture.
    recording_note: Option<NoteId>,
    prompt: Option<Prompt>,
    rename_blur: Option<Subscription>,
    search: Option<Entity<InputState>>,
    search_hits: Vec<SearchHit>,
    search_truncated: bool,
    _search_watch: Option<Subscription>,
    _subscription: Subscription,
    archivist: crate::archivist::Panel,
    epoch: u64,
    research: research::ResearchDesk,
}

pub(super) struct ModelInputs {
    pub(super) tool_rounds: Entity<InputState>,
    pub(super) groq_api_key: Entity<InputState>,
    pub(super) openai_api_key: Entity<InputState>,
    pub(super) openai_base_url: Entity<InputState>,
    pub(super) openai_model: Entity<InputState>,
    pub(super) archivist_model: Entity<InputState>,
    pub(super) speech_language: Entity<InputState>,
    pub(super) hidock_model: Entity<InputState>,
}

#[derive(Clone, Copy)]
enum ModelField {
    ToolRounds,
    GroqKey,
    OpenAiKey,
    OpenAiBase,
    OpenAiModel,
    ArchivistModel,
    SpeechLanguage,
    HidockModel,
}

impl ModelInputs {
    fn get(&self, field: ModelField) -> &Entity<InputState> {
        match field {
            ModelField::ToolRounds => &self.tool_rounds,
            ModelField::GroqKey => &self.groq_api_key,
            ModelField::OpenAiKey => &self.openai_api_key,
            ModelField::OpenAiBase => &self.openai_base_url,
            ModelField::OpenAiModel => &self.openai_model,
            ModelField::ArchivistModel => &self.archivist_model,
            ModelField::SpeechLanguage => &self.speech_language,
            ModelField::HidockModel => &self.hidock_model,
        }
    }
}

/// Microphone that runs beside one Sight recording.
enum SightVoice {
    Live(VoiceCapture),
    /// Speech was skipped because the Groq key is unset.
    NoKey,
    /// The microphone did not start. The screen capture still runs.
    Failed,
}

enum Capture {
    Idle,
    Voice(VoiceCapture),
    Screen {
        video: ScreenCapture,
        voice: SightVoice,
        path: PathBuf,
    },
    Transcribing,
    SavingScreen,
    /// Frames are being read and described.
    Reviewing,
}

enum PosterState {
    Pending,
    Ready(Arc<Image>),
    Missing,
}

struct ClipHold {
    href: String,
    position: Duration,
    duration: Duration,
}

struct Film {
    href: String,
    frames: Vec<playback::FilmFrame>,
    interval: Duration,
    timing: playback::ClipTiming,
}

/// Note width in device pixels, minus the sidebar, capped for the atlas.
fn note_frame_width(window: &Window) -> u32 {
    let note = (window.viewport_size().width.as_f32() - 260.0).max(0.0);
    let device = (note * window.scale_factor()).round().max(0.0) as u32;
    playback::frame_width(device)
}

fn resume_point(hold: &ClipHold) -> Duration {
    if !hold.duration.is_zero() && hold.position + Duration::from_millis(250) >= hold.duration {
        Duration::ZERO
    } else {
        hold.position
    }
}

fn drop_frames(frames: Vec<playback::FilmFrame>, window: &mut Window) {
    for frame in frames {
        let _ = window.drop_image(frame.image);
    }
}

enum TimingState {
    Pending,
    Ready(playback::ClipTiming),
}

fn next_epoch() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
