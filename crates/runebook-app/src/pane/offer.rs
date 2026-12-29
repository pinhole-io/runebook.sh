use super::*;

impl EditorPane {
    pub(in super::super) fn open(
        vault: Vault,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Result<Self, Error> {
        let tree = vault.tree()?;
        let index = vault.notes()?;
        let stamp = vault.stamp()?;
        let prefs = AppConfig::load().unwrap_or_default();
        let default_note_view = note_view_from(prefs.note_view);
        let models = ModelSettings::from_config(&prefs);
        let model_inputs = ModelInputs {
            tool_rounds: model_input(window, cx, &models.tool_rounds.to_string(), "250", false),
            groq_api_key: model_input(
                window,
                cx,
                &models::field_secret(&models.groq_api_key, models::GROQ_KEY_ENVS),
                "GROQ_API_KEY",
                true,
            ),
            openai_api_key: model_input(
                window,
                cx,
                &models::field_secret(&models.openai_api_key, models::OPENAI_KEY_ENVS),
                "OPENAI_API_KEY",
                true,
            ),
            openai_base_url: model_input(
                window,
                cx,
                &models.openai_base_url,
                "https://api.openai.com",
                false,
            ),
            openai_model: model_input(window, cx, &models.openai_model, "gpt-5.6-luna", false),
            archivist_model: model_input(
                window,
                cx,
                &models.archivist_model,
                "openai:gpt-6-luna",
                false,
            ),
            speech_language: model_input(
                window,
                cx,
                &prefs.speech_language,
                locale::text("capture.speech_placeholder"),
                false,
            ),
            hidock_model: model_input(
                window,
                cx,
                &prefs.hidock_model,
                locale::text("settings.hidock_model.placeholder"),
                false,
            ),
        };
        let model_watch = vec![
            watch_model(&model_inputs.tool_rounds, ModelField::ToolRounds, cx),
            watch_model(&model_inputs.groq_api_key, ModelField::GroqKey, cx),
            watch_model(&model_inputs.openai_api_key, ModelField::OpenAiKey, cx),
            watch_model(&model_inputs.openai_base_url, ModelField::OpenAiBase, cx),
            watch_model(&model_inputs.openai_model, ModelField::OpenAiModel, cx),
            watch_model(
                &model_inputs.archivist_model,
                ModelField::ArchivistModel,
                cx,
            ),
            watch_model(
                &model_inputs.speech_language,
                ModelField::SpeechLanguage,
                cx,
            ),
            watch_model(&model_inputs.hidock_model, ModelField::HidockModel, cx),
        ];
        let preview_focus = cx.focus_handle();
        let open_note = starting_note(&index, &prefs);
        let (open_kind, text) = match &open_note {
            Some(id) => note_body(&vault.read(id)?),
            None => (NoteKind::Book, String::new()),
        };
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("markdown")
                .line_number(prefs.line_numbers)
                .soft_wrap(prefs.soft_wrap)
                .default_value(text.clone())
        });
        let subscription = cx.subscribe(&editor, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.on_edit(cx);
            }
        });
        let search = cx
            .new(|cx| InputState::new(window, cx).placeholder(locale::text("search.placeholder")));
        let search_watch = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(pane) = this.pane.as_mut()
            {
                pane.refresh_search(cx);
                cx.notify();
            }
        });
        let pane = Self {
            tree_selection: open_note
                .clone()
                .map(TreeSelection::Note)
                .unwrap_or(TreeSelection::None),
            collapsed: HashSet::new(),
            row_gesture: None,
            row_rewrite: None,
            source_menu: false,
            source_pressing: false,
            preview_focus,
            saved_text: text.clone(),
            latest: text,
            open_note,
            open_kind,
            vault,
            tree,
            index,
            stamp,
            note_view: default_note_view,
            default_note_view,
            settings_open: false,
            tasks_open: false,
            tasks_show_done: false,
            key_fields: None,
            microphone: saved_microphone(prefs.microphone),
            microphone_select: None,
            microphone_watch: None,
            mic_load: 0,
            theme_select: None,
            theme_watch: None,
            research_model_select: None,
            research_model_watch: None,
            archivist_model_select: None,
            archivist_model_watch: None,
            model_load: 0,
            model_list_failed: false,
            theme: crate::theme::catalog().resolve(&prefs.theme).name.clone(),
            locale: locale::activate(&prefs.locale).to_string(),
            text_size: prefs.text_size,
            line_numbers: prefs.line_numbers,
            soft_wrap: prefs.soft_wrap,
            autosave: prefs.autosave,
            start_muted: prefs.media_muted,
            speech_model: prefs.speech_model,
            speech_language: prefs.speech_language,
            hidock_model: prefs.hidock_model,
            hidock_syncing: false,
            hidock_file: String::new(),
            reopen_last_note: prefs.reopen_last_note,
            remembered_note: prefs.last_note.clone(),
            models,
            model_inputs,
            _model_watch: model_watch,
            editor,
            dirty: false,
            notice: None,
            playback: None,
            playback_watch: 0,
            hold: None,
            media_muted: prefs.media_muted,
            seek_drag: false,
            seek_preview: None,
            timings: HashMap::new(),
            posters: HashMap::new(),
            poster_epoch: 0,
            film: None,
            loading: None,
            load_stop: None,
            picture_width: note_frame_width(window),
            capture: Capture::Idle,
            recording_note: None,
            prompt: None,
            rename_blur: None,
            search: Some(search),
            search_hits: Vec::new(),
            search_truncated: false,
            _search_watch: Some(search_watch),
            _subscription: subscription,
            archivist: crate::archivist::Panel::new(window, cx),
            epoch: next_epoch(),
            research: research::ResearchDesk::new(),
        };
        if pane.note_view == NoteView::Source {
            pane.editor.focus_handle(cx).focus(window, cx);
        }
        Ok(pane)
    }

    pub(in super::super) fn root(&self) -> &Path {
        self.vault.root()
    }

    /// Parakeet directory. Empty leaves HiDock lines without words.
    pub(in super::super) fn hidock_model(&self) -> String {
        self.hidock_model.clone()
    }

    /// Show `text` when no other notice is up.
    pub(in super::super) fn offer_notice(&mut self, text: &str) -> bool {
        if self.notice.is_some() {
            return false;
        }
        self.notice = Some(text.to_string());
        true
    }

    pub(in super::super) fn picture(&self, href: &str) -> Option<Arc<Image>> {
        match self.posters.get(href) {
            Some(PosterState::Ready(image)) => Some(Arc::clone(image)),
            _ => None,
        }
    }
}
