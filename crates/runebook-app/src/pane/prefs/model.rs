use super::*;

impl EditorPane {
    /// Load `GET /v1/models` for the current host and key.
    ///
    /// `delay` lets a host or key edit settle before the request. A newer load
    /// cancels the menu update from an older one. The key stays in the request
    /// header and is not written to an error.
    pub(in super::super) fn schedule_model_list_load(
        &mut self,
        delay: Duration,
        cx: &mut Context<Root>,
    ) {
        self.model_load = self.model_load.wrapping_add(1);
        let load = self.model_load;
        self.model_list_failed = false;
        let base = models::resolve_openai_base(&self.models.openai_base_url);
        let key = models::resolve_openai_key(&self.models.openai_api_key).unwrap_or_default();
        cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let current = this
                .update(cx, |root, _| {
                    root.pane
                        .as_ref()
                        .is_some_and(|pane| pane.model_load == load && pane.settings_open)
                })
                .unwrap_or(false);
            if !current {
                return;
            }
            let listed = cx
                .background_executor()
                .spawn(async move { models::fetch_model_ids(&base, &key) })
                .await;
            this.update_in(cx, |root, window, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if pane.model_load != load || !pane.settings_open {
                    return;
                }
                pane.show_model_selects(listed, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(in super::super) fn show_model_selects(
        &mut self,
        listed: models::ListedModels,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let (failed, ids) = match listed {
            models::ListedModels::Ready(ids) => (false, ids),
            models::ListedModels::Failed => (true, Vec::new()),
        };
        self.model_list_failed = failed;
        let research = self.models.openai_model.clone();
        let archivist = self.models.archivist_model.clone();
        let names = models::model_choices(
            locale::text("settings.model.default"),
            &ids,
            &[research.as_str(), archivist.as_str()],
        );
        let (research_select, research_watch) = Self::model_select(
            names.clone(),
            &research,
            ModelField::OpenAiModel,
            window,
            cx,
        );
        let (archivist_select, archivist_watch) =
            Self::model_select(names, &archivist, ModelField::ArchivistModel, window, cx);
        self.research_model_select = Some(research_select);
        self.research_model_watch = Some(research_watch);
        self.archivist_model_select = Some(archivist_select);
        self.archivist_model_watch = Some(archivist_watch);
    }

    pub(in super::super) fn model_select(
        names: Vec<String>,
        saved: &str,
        field: ModelField,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> (Entity<SelectState<SearchableVec<String>>>, Subscription) {
        let selected_label = if saved.is_empty() {
            locale::text("settings.model.default").to_string()
        } else {
            saved.to_string()
        };
        let selected = names
            .iter()
            .position(|item| item == &selected_label)
            .unwrap_or(0);
        let select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(names),
                Some(IndexPath::new(selected)),
                window,
                cx,
            )
            .searchable(true)
        });
        let watch = cx.subscribe(
            &select,
            move |root, _, event: &SelectEvent<SearchableVec<String>>, cx| {
                let SelectEvent::Confirm(value) = event;
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                let name = value
                    .clone()
                    .unwrap_or_else(|| locale::text("settings.model.default").to_string());
                pane.apply_listed_model(field, name);
                cx.notify();
            },
        );
        (select, watch)
    }

    /// Save a model from the menu. The default row stores an empty field.
    pub(in super::super) fn apply_listed_model(&mut self, field: ModelField, name: String) {
        let value = if name == locale::text("settings.model.default") {
            String::new()
        } else {
            name
        };
        match field {
            ModelField::OpenAiModel => {
                if value == self.models.openai_model {
                    return;
                }
                self.models.openai_model = value;
            }
            ModelField::ArchivistModel => {
                if value == self.models.archivist_model {
                    return;
                }
                self.models.archivist_model = value;
                self.archivist.end_session();
            }
            _ => return,
        }
        self.store_models();
    }

    /// Apply `name` and save it. An unknown name is ignored.
    pub(in super::super) fn apply_theme(&mut self, name: String, cx: &mut Context<Root>) {
        let Some(loaded) = crate::theme::catalog().by_name(&name).cloned() else {
            return;
        };
        let size = self.text_size;
        crate::theme::apply(&loaded, cx);
        self.choose_theme(name);
        crate::theme::apply_text_size(size, cx);
    }

    pub(in super::super) fn begin_microphone_load(&mut self, cx: &mut Context<Root>) {
        self.microphone_select = None;
        self.microphone_watch = None;
        self.mic_load = self.mic_load.wrapping_add(1);
        let load = self.mic_load;
        cx.spawn(async move |this, cx| {
            let names = cx
                .background_executor()
                .spawn(async { list_input_devices() })
                .await;
            this.update_in(cx, |root, window, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if pane.mic_load != load || !pane.settings_open {
                    return;
                }
                pane.show_microphones(names, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Save the Groq transcription model.
    pub(in super::super) fn choose_speech_model(&mut self, model: SpeechModel) {
        self.speech_model = model;
        self.store_setting(move |config| config.speech_model = model);
    }

    pub(in super::super) fn apply_model_field(
        &mut self,
        field: ModelField,
        cx: &mut Context<Root>,
    ) {
        let raw = self.model_inputs.get(field).read(cx).value().to_string();
        let Some(text) = models::bounded(&raw) else {
            self.notice = Some(locale::text("notice.value_long").to_string());
            return;
        };
        match field {
            ModelField::ToolRounds => {
                let Some(rounds) = models::accept_tool_rounds(text) else {
                    self.notice = Some(locale::text("notice.tool_rounds").to_string());
                    return;
                };
                if rounds == self.models.tool_rounds {
                    return;
                }
                self.models.tool_rounds = rounds;
                self.archivist.end_session();
            }
            ModelField::GroqKey => {
                if text == self.models.groq_api_key {
                    return;
                }
                self.models.groq_api_key = text.to_string();
                self.archivist.end_session();
            }
            ModelField::OpenAiKey => {
                if text == self.models.openai_api_key {
                    return;
                }
                self.models.openai_api_key = text.to_string();
            }
            ModelField::OpenAiBase => {
                if text == self.models.openai_base_url {
                    return;
                }
                self.models.openai_base_url = text.to_string();
            }
            ModelField::OpenAiModel => {
                if text == self.models.openai_model {
                    return;
                }
                self.models.openai_model = text.to_string();
            }
            ModelField::ArchivistModel => {
                if text == self.models.archivist_model {
                    return;
                }
                self.models.archivist_model = text.to_string();
                self.archivist.end_session();
            }
            ModelField::SpeechLanguage => {
                self.apply_speech_language(text);
                return;
            }
            ModelField::HidockModel => {
                if text == self.hidock_model {
                    return;
                }
                self.hidock_model = text.to_string();
                let saved = self.hidock_model.clone();
                self.store_setting(move |config| config.hidock_model = saved);
                return;
            }
        }
        self.store_models();
        if self.settings_open && matches!(field, ModelField::OpenAiKey | ModelField::OpenAiBase) {
            self.schedule_model_list_load(Duration::from_millis(400), cx);
        }
    }

    pub(in super::super) fn apply_speech_language(&mut self, text: &str) {
        let next = match models::accept_language(text) {
            models::LanguageEdit::Pending => return,
            models::LanguageEdit::Reject => {
                self.notice = Some(locale::text("notice.language").to_string());
                return;
            }
            models::LanguageEdit::Set(value) => value,
        };
        if self.notice.as_deref() == Some(locale::text("notice.language")) {
            self.notice = None;
        }
        if next == self.speech_language {
            return;
        }
        self.speech_language = next.clone();
        self.store_setting(move |config| config.speech_language = next);
    }

    pub(in super::super) fn store_models(&mut self) {
        let models = self.models.clone();
        self.store_setting(move |config| {
            config.tool_rounds = models.tool_rounds;
            config.groq_api_key = models.groq_api_key.clone();
            config.openai_api_key = models.openai_api_key.clone();
            config.openai_base_url = models.openai_base_url.clone();
            config.openai_model = models.openai_model.clone();
            config.archivist_model = models.archivist_model.clone();
        });
    }
}
