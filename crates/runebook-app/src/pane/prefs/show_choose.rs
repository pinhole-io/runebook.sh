use super::*;

impl EditorPane {
    /// Open or close settings in the note area.
    ///
    /// Opening settings builds the theme list, the microphone list, and the model list.
    pub(in super::super) fn toggle_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        self.settings_open = !self.settings_open;
        if self.settings_open {
            self.tasks_open = false;
            self.show_themes(window, cx);
            self.begin_microphone_load(cx);
            self.schedule_model_list_load(Duration::ZERO, cx);
            self.prepare_keys(window, cx);
        } else {
            self.close_keys();
        }
    }

    /// Fill the theme menu from the catalog. A theme added while Settings is open
    /// shows up the next time Settings opens.
    pub(in super::super) fn show_themes(&mut self, window: &mut Window, cx: &mut Context<Root>) {
        let names = crate::theme::catalog().names();
        let selected = names
            .iter()
            .position(|name| name == &self.theme)
            .unwrap_or(0);
        let select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(names),
                Some(IndexPath::new(selected)),
                window,
                cx,
            )
        });
        self.theme_watch = Some(cx.subscribe(
            &select,
            |root, _, event: &SelectEvent<SearchableVec<String>>, cx| {
                let SelectEvent::Confirm(Some(name)) = event else {
                    return;
                };
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                pane.apply_theme(name.clone(), cx);
                cx.notify();
            },
        ));
        self.theme_select = Some(select);
    }

    pub(in super::super) fn show_microphones(
        &mut self,
        mut names: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        if let Some(saved) = self.microphone.clone()
            && !names.iter().any(|item| item == &saved)
        {
            names.push(saved);
        }
        let selected_label = self
            .microphone
            .clone()
            .unwrap_or_else(|| locale::text("mic.system").to_string());
        let mut items = Vec::with_capacity(names.len() + 1);
        items.push(locale::text("mic.system").to_string());
        items.extend(names);
        let selected = items
            .iter()
            .position(|item| item == &selected_label)
            .unwrap_or(0);
        let select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(items),
                Some(IndexPath::new(selected)),
                window,
                cx,
            )
        });
        self.microphone_watch = Some(cx.subscribe(
            &select,
            |root, _, event: &SelectEvent<SearchableVec<String>>, cx| {
                let SelectEvent::Confirm(value) = event;
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                pane.apply_microphone(value.clone());
                cx.notify();
            },
        ));
        self.microphone_select = Some(select);
    }

    pub(in super::super) fn apply_microphone(&mut self, value: Option<String>) {
        let name = match value.as_deref() {
            Some(name) if name == locale::text("mic.system") => None,
            None => None,
            Some(name) => Some(name.to_string()),
        };
        self.microphone = name.clone();
        self.store_setting(|config| config.microphone = name);
    }

    /// Save the window language and refresh text that was captured earlier.
    pub(in super::super) fn choose_locale(
        &mut self,
        code: &str,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let code = locale::activate(code);
        if self.locale == code {
            return;
        }
        self.locale = code.to_string();
        self.refresh_placeholders(window, cx);
        if self.settings_open {
            self.begin_microphone_load(cx);
        }
        let saved = self.locale.clone();
        self.store_setting(move |config| config.locale = saved);
    }

    pub(in super::super) fn refresh_placeholders(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let speech = locale::text("capture.speech_placeholder");
        self.model_inputs
            .speech_language
            .update(cx, |state, cx| state.set_placeholder(speech, window, cx));
        if let Some(search) = self.search.clone() {
            let label = locale::text("search.placeholder");
            search.update(cx, |state, cx| state.set_placeholder(label, window, cx));
        }
        if let Some(rewrite) = self.row_rewrite.clone() {
            let label = locale::text("preview.rewrite_placeholder");
            rewrite.update(cx, |state, cx| state.set_placeholder(label, window, cx));
        }
        self.archivist.set_draft_placeholder(window, cx);
    }

    /// Save the window theme. The caller already applied it to the window.
    pub(in super::super) fn choose_theme(&mut self, name: String) {
        self.theme = name.clone();
        self.store_setting(move |config| config.theme = name);
    }

    /// Save the text size. The caller already applied it to the window.
    pub(in super::super) fn choose_text_size(&mut self, size: TextSize) {
        self.text_size = size;
        self.store_setting(move |config| config.text_size = size);
    }

    /// Show or hide source line numbers, and save that choice.
    pub(in super::super) fn choose_line_numbers(
        &mut self,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        if self.line_numbers == on {
            return;
        }
        self.line_numbers = on;
        self.editor
            .update(cx, |state, cx| state.set_line_number(on, window, cx));
        self.store_setting(move |config| config.line_numbers = on);
    }

    /// Wrap or scroll long source lines, and save that choice.
    pub(in super::super) fn choose_soft_wrap(
        &mut self,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        if self.soft_wrap == on {
            return;
        }
        self.soft_wrap = on;
        self.editor
            .update(cx, |state, cx| state.set_soft_wrap(on, window, cx));
        self.store_setting(move |config| config.soft_wrap = on);
    }

    /// Save when edits are written. Manual waits for leave or close.
    pub(in super::super) fn choose_autosave(&mut self, pace: AutosavePace) {
        self.autosave = pace;
        self.store_setting(move |config| config.autosave = pace);
    }

    /// Delay before the next autosave. Manual is `None`.
    pub(crate) fn autosave_delay(&self) -> Option<Duration> {
        self.autosave.delay_ms().map(Duration::from_millis)
    }

    /// Start new clips muted, and apply that to the clip that is playing.
    pub(in super::super) fn choose_start_muted(&mut self, on: bool) {
        self.start_muted = on;
        self.media_muted = on;
        if let Some(play) = &self.playback {
            play.set_muted(on);
        }
        self.store_setting(move |config| config.media_muted = on);
    }

    /// Save whether the next launch opens the last note.
    pub(in super::super) fn choose_reopen_last_note(&mut self, on: bool) {
        self.reopen_last_note = on;
        self.store_setting(move |config| config.reopen_last_note = on);
        if on && let Some(id) = self.open_note.clone() {
            self.remember_note(&id);
        }
    }

    /// Remember `id` for the next launch.
    pub(in super::super) fn remember_note(&mut self, id: &NoteId) {
        let saved = id.to_string();
        if self.remembered_note.as_deref() == Some(saved.as_str()) {
            return;
        }
        self.remembered_note = Some(saved.clone());
        self.store_setting(move |config| config.last_note = Some(saved));
    }

    /// Save the default note view and show that view on the open note.
    pub(in super::super) fn choose_note_view(
        &mut self,
        view: NoteView,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        self.default_note_view = view;
        self.show_note_view(view, window, cx);
        let choice = note_view_choice(view);
        self.store_setting(|config| config.note_view = choice);
    }

    pub(in super::super) fn show_note_view(
        &mut self,
        view: NoteView,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        if self.research_note_open() {
            self.note_view = NoteView::Preview;
            return;
        }
        self.note_view = view;
        if view == NoteView::Source {
            self.editor.focus_handle(cx).focus(window, cx);
        }
    }

    pub(in super::super) fn store_setting(&mut self, change: impl FnOnce(&mut AppConfig)) {
        if let Err(err) = save_setting(change) {
            self.notice = Some(self.redact_notice(&err));
        }
    }

    pub(in super::super) fn redact_notice(&self, text: &str) -> String {
        let mut secrets = vec![
            self.models.groq_api_key.clone(),
            self.models.openai_api_key.clone(),
        ];
        secrets.extend(models::env_secrets());
        models::redact_secrets(text, secrets.iter().map(String::as_str))
    }

    pub(in super::super) fn saved_secrets(&self) -> Vec<String> {
        [
            self.models.groq_api_key.as_str(),
            self.models.openai_api_key.as_str(),
        ]
        .into_iter()
        .map(str::trim)
        .filter(|value| value.len() >= 8)
        .map(str::to_string)
        .collect()
    }

    pub(in super::super) fn groq_ready(&self) -> bool {
        models::resolve_groq_key(&self.models.groq_api_key).is_some()
    }

    pub(crate) fn archivist_ready(&self) -> bool {
        self.archivist_access().is_some()
    }

    pub(crate) fn archivist_key_message(&self) -> &'static str {
        crate::archivist::missing_model_key(&models::resolve_archivist_model(
            &self.models.archivist_model,
        ))
    }

    pub(crate) fn archivist_access(&self) -> Option<crate::archivist::ModelAccess> {
        let model = models::resolve_archivist_model(&self.models.archivist_model);
        let groq_key = self.groq_key().unwrap_or_default();
        let openai_key =
            models::resolve_openai_key(&self.models.openai_api_key).unwrap_or_default();
        let openai_base_url = models::resolve_openai_base(&self.models.openai_base_url);
        if !crate::archivist::has_model_key(&model, &groq_key, &openai_key) {
            return None;
        }
        Some(crate::archivist::ModelAccess {
            groq_key,
            openai_key,
            openai_base_url,
            model,
            tool_rounds: self.models.tool_rounds,
        })
    }

    pub(in super::super) fn groq_key(&self) -> Option<String> {
        models::resolve_groq_key(&self.models.groq_api_key)
    }
}
