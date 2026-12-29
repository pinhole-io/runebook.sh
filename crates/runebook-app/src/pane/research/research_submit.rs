use super::card::redact_research;
use super::*;

impl EditorPane {
    pub(super) fn research_chat(
        &self,
        run: &Investigation,
    ) -> Result<superglue::chat::ChatOptions, String> {
        let key =
            crate::models::resolve_openai_key(&self.models.openai_api_key).unwrap_or_default();
        run.prepare(
            &key,
            &crate::models::resolve_openai_base(&self.models.openai_base_url),
            &crate::models::resolve_openai_model(&self.models.openai_model),
            self.models.tool_rounds,
        )
        .map_err(|err| match err {
            ResearchError::MissingKey => locale::text("research.openai_key").to_string(),
            other => other.to_string(),
        })
    }

    pub(in super::super) fn open_research_wizard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        self.settings_open = false;
        self.tasks_open = false;
        self.research.asking = false;
        self.research.epoch = self.research.epoch.wrapping_add(1);
        let query = cx.new(|cx| InputState::new(window, cx));
        self.research.wizard = Some(Wizard {
            query,
            asked: String::new(),
            questions: Vec::new(),
        });
        self.notice = None;
    }

    pub(in super::super) fn cancel_research_wizard(&mut self) {
        self.research.asking = false;
        self.research.epoch = self.research.epoch.wrapping_add(1);
        self.research.wizard = None;
    }

    pub(in super::super) fn submit_research_query(&mut self, cx: &mut Context<Root>) {
        let Some(wizard) = &self.research.wizard else {
            return;
        };
        if self.research.asking {
            return;
        }
        let query = wizard.query.read(cx).value().trim().to_string();
        if query.is_empty() {
            self.notice = Some(locale::text("research.enter_question").to_string());
            return;
        }
        let key =
            crate::models::resolve_openai_key(&self.models.openai_api_key).unwrap_or_default();
        let options = match chat_options(
            &key,
            &crate::models::resolve_openai_base(&self.models.openai_base_url),
            &crate::models::resolve_openai_model(&self.models.openai_model),
            self.models.tool_rounds,
            Some(CancellationToken::new()),
        ) {
            Ok(options) => options,
            Err(ResearchError::MissingKey) => {
                self.notice = Some(self.redact_notice(locale::text("research.openai_key")));
                return;
            }
            Err(err) => {
                self.notice = Some(self.redact_notice(&err.to_string()));
                return;
            }
        };
        self.research.asking = true;
        self.research.epoch = self.research.epoch.wrapping_add(1);
        self.notice = None;
        let epoch = self.research.epoch;
        let vault_epoch = self.epoch;
        let asked = query.clone();
        let secrets = self.saved_secrets();
        cx.spawn(async move |this, cx| {
            let task = runtime().spawn(async move { clarifying_questions(&asked, &options).await });
            let raw = task.await.unwrap_or(Err(ResearchError::Stopped));
            this.update_in(cx, |root, window, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if !pane.same_epoch(vault_epoch) || pane.research.epoch != epoch {
                    return;
                }
                pane.research.asking = false;
                match raw {
                    Ok(text) => {
                        let questions = questions_from_reply(&text);
                        if questions.is_empty() {
                            pane.begin_research(query, Vec::new(), window, cx);
                        } else {
                            pane.show_research_questions(query, questions, window, cx);
                        }
                    }
                    Err(err) => {
                        let text = match err {
                            ResearchError::Stopped => {
                                locale::text("research.question_stopped").to_string()
                            }
                            other => other.to_string(),
                        };
                        pane.notice = Some(redact_research(text, &secrets));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(in super::super) fn submit_research_answers(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let Some(wizard) = &self.research.wizard else {
            return;
        };
        let query = if wizard.asked.is_empty() {
            wizard.query.read(cx).value().trim().to_string()
        } else {
            wizard.asked.clone()
        };
        let answers = wizard
            .questions
            .iter()
            .map(|question| {
                (
                    question.prompt.clone(),
                    question.answer.read(cx).value().trim().to_string(),
                )
            })
            .collect();
        self.begin_research(query, answers, window, cx);
    }

    pub(in super::super) fn open_research_note(
        &mut self,
        id: NoteId,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        if let Err(err) = self.load_note(id, window, cx) {
            self.notice = Some(err);
        }
    }

    pub(in super::super) fn stop_research(&mut self, id: &NoteId) {
        let Some(job) = self.research.jobs.iter().find(|job| job.run.note() == id) else {
            return;
        };
        if job.running {
            job.run.cancel();
            return;
        }
        self.research.jobs.retain(|job| job.run.note() != id);
    }

    pub(super) fn show_research_questions(
        &mut self,
        query: String,
        questions: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let Some(wizard) = &mut self.research.wizard else {
            return;
        };
        wizard.asked = query;
        wizard.questions = questions
            .into_iter()
            .map(|prompt| QuestionField {
                prompt,
                answer: cx.new(|cx| InputState::new(window, cx)),
            })
            .collect();
    }

    pub(super) fn begin_research(
        &mut self,
        query: String,
        answers: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let parent = self.parent_folder();
        let id = match unique_research_id(&self.index, &parent, &query) {
            Ok(id) => id,
            Err(ResearchError::FolderFull) => {
                self.notice = Some(locale::text("research.folder_full").to_string());
                return;
            }
            Err(err) => {
                self.notice = Some(err.to_string());
                return;
            }
        };
        let body = research_note_body(id.name(), &query, &answers);
        let file = encode_note(NoteKind::Research, &body);
        if let Err(err) = self.create_and_open(id.clone(), &file, window, cx) {
            self.notice = Some(err);
            return;
        }
        self.research.wizard = None;
        self.research.asking = false;
        self.research.jobs.push(Job {
            run: Investigation::start(id, query, answers),
            started: None,
            running: false,
        });
        self.pump_research(window, cx);
    }

    pub(super) fn pump_research(&mut self, window: &mut Window, cx: &mut Context<Root>) {
        if self.research.jobs.iter().any(|job| job.running) {
            return;
        }
        let Some(index) = self.research.jobs.iter().position(|job| !job.running) else {
            return;
        };
        let job = &mut self.research.jobs[index];
        job.running = true;
        job.started = Some(Instant::now());
        let note = job.run.note().clone();
        let run = job.run.clone();
        let vault_epoch = self.epoch;
        let secrets = self.saved_secrets();
        let rounds = self.models.tool_rounds;
        let options = match self.research_chat(&run) {
            Ok(options) => options,
            Err(err) => {
                let message = redact_research(err, &secrets);
                self.finish_research(&note, InvestigateEnd::Failed(message), window, cx);
                return;
            }
        };
        cx.spawn(async move |this, cx| {
            let task = runtime().spawn(async move {
                match run.run(options, rounds).await {
                    InvestigateEnd::Failed(text) => {
                        InvestigateEnd::Failed(redact_research(text, &secrets))
                    }
                    end => end,
                }
            });
            loop {
                if task.is_finished() {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
                this.update_in(cx, |root, window, cx| {
                    if let Some(pane) = root.pane.as_mut()
                        && pane.same_epoch(vault_epoch)
                    {
                        pane.publish_research_plan(&note, window, cx);
                        cx.notify();
                    }
                })
                .ok();
            }
            let end = task.await.unwrap_or(InvestigateEnd::Failed(
                "the investigation stopped".to_string(),
            ));
            this.update_in(cx, |root, window, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if pane.same_epoch(vault_epoch) {
                    pane.finish_research(&note, end, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn finish_research(
        &mut self,
        id: &NoteId,
        end: InvestigateEnd,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        self.publish_research_plan(id, window, cx);
        self.research.jobs.retain(|job| job.run.note() != id);
        match end {
            InvestigateEnd::Findings(text) => {
                self.write_research_block(id, &format!("## Findings\n\n{text}"), window, cx);
            }
            InvestigateEnd::Failed(text) => {
                self.write_research_block(
                    id,
                    &format!("The investigation stopped.\n\n{text}"),
                    window,
                    cx,
                );
            }
            InvestigateEnd::Stopped => {}
        }
        self.pump_research(window, cx);
    }

    pub(super) fn write_research_block(
        &mut self,
        id: &NoteId,
        block: &str,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let (kind, body) = if self.open_note.as_ref() == Some(id) {
            (self.open_kind, self.latest.clone())
        } else {
            let Ok(file) = self.vault.read(id) else {
                return;
            };
            let (kind, body) = decode_note(&file);
            (kind, body.to_string())
        };
        let Ok(file) = store_block(&self.vault, id, kind, &body, block) else {
            return;
        };
        if self.open_note.as_ref() == Some(id) {
            self.apply_file(&file, window, cx);
        }
    }

    pub(super) fn publish_research_plan(
        &mut self,
        id: &NoteId,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let Some(plan) = self
            .research
            .jobs
            .iter()
            .find(|job| job.run.note() == id)
            .map(|job| job.run.plan_text())
        else {
            return;
        };
        let body = self.research_body(id);
        let kind = if self.open_note.as_ref() == Some(id) {
            self.open_kind
        } else {
            let Ok(file) = self.vault.read(id) else {
                return;
            };
            decode_note(&file).0
        };
        let Ok(Some(file)) = store_plan(&self.vault, id, kind, &body, &plan) else {
            return;
        };
        if self.open_note.as_ref() == Some(id) {
            self.apply_file(&file, window, cx);
        }
    }

    pub(super) fn research_body(&self, id: &NoteId) -> String {
        if self.open_note.as_ref() == Some(id) {
            return self.latest.clone();
        }
        self.vault
            .read(id)
            .map(|file| decode_note(&file).1.to_string())
            .unwrap_or_default()
    }
}
