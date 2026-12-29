use super::*;

impl Panel {
    pub(crate) fn has_held(&self) -> bool {
        !self.held.is_empty()
    }

    /// Remember rows until the next send. An empty body is ignored.
    ///
    /// `label` is the file name and the line range. The same lines replace
    /// the parked text, so a later edit of that range stays current.
    pub(crate) fn hold_rows(&mut self, note_id: String, source: String, label: String) {
        let source = source.trim_matches(['\n', '\r']).to_string();
        if source.trim().is_empty() {
            return;
        }
        if let Some(row) = self
            .held
            .iter_mut()
            .find(|row| row.note_id == note_id && row.label == label)
        {
            row.source = source;
            return;
        }
        self.held.push(HeldRows {
            note_id,
            source,
            label,
        });
    }

    pub(crate) fn dismiss_held(&mut self, index: usize) {
        if index < self.held.len() {
            self.held.remove(index);
        }
    }

    /// Drop parked rows for one note after a rewrite of that note.
    pub(crate) fn drop_held_note(&mut self, note_id: &str) {
        self.held.retain(|row| row.note_id != note_id);
    }

    pub(crate) fn take_held(&mut self) -> Vec<(String, String, String)> {
        self.held
            .drain(..)
            .map(|row| (row.note_id, row.source, row.label))
            .collect()
    }

    /// Copy parked rows. The send keeps them until the file read succeeds.
    pub(crate) fn held_pairs(&self) -> Vec<(String, String)> {
        self.held
            .iter()
            .map(|row| (row.note_id.clone(), row.source.clone()))
            .collect()
    }

    /// Drop the rows that this send already copied.
    pub(crate) fn drop_sent_held(&mut self, sent: &[(String, String)]) {
        for (note_id, source) in sent {
            if let Some(index) = self
                .held
                .iter()
                .position(|row| row.note_id == *note_id && row.source == *source)
            {
                self.held.remove(index);
            }
        }
    }

    pub(crate) fn has_files(&self) -> bool {
        !self.files.is_empty()
    }

    /// Park files for the next send. More than 8 files adds none of them.
    pub(crate) fn hold_files(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        let mut added = Vec::new();
        for path in paths {
            if self.files.iter().any(|file| file.path == path) {
                continue;
            }
            let name = runebook_agent::file_name(&path);
            added.push(runebook_agent::ParkedFile { path, name });
        }
        if self.files.len() + added.len() > runebook_agent::MAX_FILES {
            return Err(locale::text("archivist.max_files").to_string());
        }
        if added.is_empty() {
            return Ok(());
        }
        self.files.extend(added);
        Ok(())
    }

    pub(crate) fn dismiss_file(&mut self, index: usize) {
        if self.busy || index >= self.files.len() {
            return;
        }
        self.files.remove(index);
    }

    pub(crate) fn file_paths(&self) -> Vec<PathBuf> {
        self.files.iter().map(|file| file.path.clone()).collect()
    }

    /// Drop the paths that this send already copied.
    pub(crate) fn drop_sent_files(&mut self, paths: &[PathBuf]) {
        self.files.retain(|file| !paths.contains(&file.path));
    }

    /// Show an error and leave parked files in place.
    pub(crate) fn note_error(&mut self, error: String) {
        self.lines.push(Line::Error(error));
        self.follow_log();
    }

    /// Mark the panel busy while files are read.
    pub(crate) fn begin_read(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.reading = true;
        true
    }

    /// The file read failed. Parked files stay.
    pub(crate) fn fail_read(&mut self, error: String) {
        if !self.reading {
            return;
        }
        self.reading = false;
        self.busy = false;
        self.lines.push(Line::Error(error));
        self.follow_log();
    }

    /// The vault changed before the file read finished.
    pub(crate) fn cancel_read(&mut self) {
        if !self.reading {
            return;
        }
        self.reading = false;
        self.busy = false;
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.busy
    }

    /// `true` while parked files are read, before the model turn starts.
    pub(crate) fn is_reading(&self) -> bool {
        self.reading
    }

    /// Drop the transcript and the model memory of this chat.
    ///
    /// A running turn stays busy until it ends, and its reply is not shown.
    /// A file read that has not reached the model stops. Parked files stay.
    pub(crate) fn clear_conversation(&mut self) {
        self.lines.clear();
        self.live = LiveText::default();
        self.live_rendered = RenderedMarkdown::default();
        self.session = None;
        self.log_scroll.scroll_to_bottom();
        if self.reading {
            self.reading = false;
            self.busy = false;
            return;
        }
        if self.busy {
            self.drop_session = true;
            self.discarded_turn = Some(self.turn);
        }
    }

    /// Draft text with surrounding whitespace removed.
    pub(crate) fn draft_text(&self, cx: &Context<Root>) -> String {
        self.draft.read(cx).value().trim().to_string()
    }

    /// Set the draft placeholder from the active locale.
    pub(crate) fn set_draft_placeholder(&self, window: &mut Window, cx: &mut Context<Root>) {
        let label = locale::text("archivist.placeholder");
        self.draft
            .update(cx, |state, cx| state.set_placeholder(label, window, cx));
    }

    /// Clear the draft after a send is accepted.
    pub(crate) fn clear_draft(&self, window: &mut Window, cx: &mut Context<Root>) {
        self.draft
            .update(cx, |state, cx| state.set_value(String::new(), window, cx));
    }

    /// Clear the draft when it is still the text that was sent.
    pub(crate) fn clear_draft_if(&self, sent: &str, window: &mut Window, cx: &mut Context<Root>) {
        if self.draft_text(cx) == sent {
            self.clear_draft(window, cx);
        }
    }

    /// Take the session and mark this turn busy.
    pub(super) fn begin(&mut self, text: String) -> (Option<Session>, u64) {
        self.reading = false;
        self.busy = true;
        self.live = LiveText::default();
        self.live_rendered = RenderedMarkdown::default();
        self.lines.push(Line::User(text));
        self.turn = self.turn.wrapping_add(1);
        self.log_scroll.scroll_to_bottom();
        (self.session.take(), self.turn)
    }

    /// Run one turn on the Archivist runtime and apply vault changes on `epoch`.
    /// Drop the saved session so the next turn reads Settings again.
    pub(crate) fn end_session(&mut self) {
        if self.busy {
            self.drop_session = true;
        }
        self.session = None;
    }

    pub(crate) fn launch(
        &mut self,
        text: String,
        vault: Vault,
        epoch: u64,
        access: ModelAccess,
        cx: &mut Context<Root>,
    ) {
        let message = ChatMessage::text("user", text.clone());
        self.launch_message(text, message, vault, epoch, access, cx);
    }

    /// Read parked files, then start the model turn.
    ///
    /// A bad file leaves the parked files in place and shows the error.
    pub(crate) fn launch_files(
        &mut self,
        launch: FileLaunch,
        vault: Vault,
        epoch: u64,
        access: ModelAccess,
        cx: &mut Context<Root>,
    ) {
        if !self.reading {
            return;
        }
        let FileLaunch {
            instruction,
            draft,
            held,
            paths,
        } = launch;
        let sent_paths = paths.clone();
        cx.spawn(async move |this, cx| {
            let built = runtime()
                .spawn_blocking(move || runebook_agent::prepare(&instruction, &paths))
                .await;
            let built = match built {
                Ok(Ok(pair)) => Ok(pair),
                Ok(Err(err)) => Err(attach_notice(&err)),
                Err(_) => Err(locale::text("archivist.read_failed").to_string()),
            };
            this.update_in(cx, |root, window, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if !pane.same_epoch(epoch) {
                    pane.cancel_archivist_read();
                    cx.notify();
                    return;
                }
                match built {
                    Err(err) => pane.fail_archivist_read(err),
                    Ok((display, message)) => pane.accept_archivist_files(
                        AcceptedRead {
                            display,
                            message,
                            held: &held,
                            paths: &sent_paths,
                            draft: &draft,
                        },
                        vault,
                        epoch,
                        access,
                        window,
                        cx,
                    ),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn launch_message(
        &mut self,
        display: String,
        message: ChatMessage,
        vault: Vault,
        epoch: u64,
        access: ModelAccess,
        cx: &mut Context<Root>,
    ) {
        let (session, turn) = self.begin(display);
        let draft = Arc::new(Mutex::new(LiveText::default()));
        let watch = Arc::clone(&draft);
        cx.spawn(async move |this, cx| {
            let task = runtime()
                .spawn(async move { run_turn(session, vault, message, draft, access).await });
            loop {
                let pending = !task.is_finished();
                let snap = live_snapshot(&watch);
                this.update_in(cx, |root, _, cx| {
                    let Some(pane) = root.pane.as_mut() else {
                        return;
                    };
                    if pane.same_epoch(epoch) && pane.show_archivist_live(turn, snap) {
                        cx.notify();
                    }
                })
                .ok();
                if !pending {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
            }
            let done = match task.await {
                Ok(done) => done,
                Err(_) => Turn::stopped(),
            };
            this.update_in(cx, |root, window, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if !pane.same_epoch(epoch) {
                    return;
                }
                pane.finish_archivist(turn, done, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Replace the in-progress reply for this turn. Returns whether the text changed.
    pub(crate) fn show_live(&mut self, turn: u64, next: LiveText) -> bool {
        if turn != self.turn || !self.busy || self.discarded_turn == Some(turn) || next == self.live
        {
            return false;
        }
        self.live_rendered = RenderedMarkdown {
            thinking: SharedString::from(next.thinking.as_str()),
            body: SharedString::from(next.body.as_str()),
        };
        self.live = next;
        self.follow_log();
        true
    }
}
