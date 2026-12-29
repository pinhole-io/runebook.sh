use super::*;

impl Root {
    pub(crate) fn schedule_autosave(&mut self, cx: &mut Context<Self>) {
        self.autosave_gen = self.autosave_gen.wrapping_add(1);
        let Some(delay) = self.pane.as_ref().and_then(|pane| pane.autosave_delay()) else {
            return;
        };
        let generation = self.autosave_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| {
                if this.autosave_gen == generation {
                    this.flush(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn schedule_dock_save(
        &mut self,
        files: Pixels,
        archivist: Pixels,
        cx: &mut Context<Self>,
    ) {
        self.dock_save_gen = self.dock_save_gen.wrapping_add(1);
        let generation = self.dock_save_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            this.update(cx, |this, _cx| {
                if this.dock_save_gen != generation {
                    return;
                }
                let json = serde_json::json!({
                    "version": crate::dock::LAYOUT_VERSION,
                    "files": files.as_f32(),
                    "archivist": archivist.as_f32(),
                });
                let Ok(json) = serde_json::to_string(&json) else {
                    return;
                };
                if json.len() > crate::dock::LAYOUT_LIMIT {
                    return;
                }
                save_setting(|config| config.dock_layout = Some(json)).ok();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn on_edit(&mut self, cx: &mut Context<Self>) {
        let Some(pane) = self.pane.as_mut() else {
            return;
        };
        if pane.capture_edit(cx) {
            self.schedule_autosave(cx);
        }
        cx.notify();
    }

    pub(crate) fn open_note(&mut self, id: NoteId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.flush(cx) {
            cx.notify();
            return;
        }
        if let Some(pane) = self.pane.as_mut()
            && let Err(err) = pane.load_note(id, window, cx)
        {
            pane.set_notice(err);
        }
        cx.notify();
    }

    pub(crate) fn follow_link(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !url.starts_with("runebook://") {
            if runebook::is_external_url(url) {
                cx.open_url(url);
            } else if let Err(err) = self.open_media(url) {
                self.set_notice(err);
            }
            cx.notify();
            return;
        }
        let Some(target) = runebook::note_target_from_url(url) else {
            self.set_notice(locale::text("link.not_note"));
            cx.notify();
            return;
        };
        let Some(resolved) = self.pane.as_ref().map(|pane| pane.index().resolve(&target)) else {
            return;
        };
        match resolved {
            runebook::ResolveResult::Exact(id) | runebook::ResolveResult::UniqueStem(id) => {
                self.open_note(id, window, cx);
            }
            runebook::ResolveResult::Missing => self.create_missing(&target, window, cx),
            runebook::ResolveResult::Ambiguous(ids) => {
                let names = ids
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                self.set_notice(locale::format(
                    "link.ambiguous",
                    &[("target", target.as_str()), ("names", &names)],
                ));
                cx.notify();
            }
        }
    }

    pub(crate) fn open_media(&self, href: &str) -> Result<(), String> {
        let Some(pane) = self.pane.as_ref() else {
            return Err(locale::text("media.open_note").to_string());
        };
        let path = pane.media_path(href)?;
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        match crate::markdown_view::spawn_desktop_open(&path) {
            Ok(mut child) => match child.wait() {
                Ok(status) if status.success() => Ok(()),
                Ok(_) => Err(locale::text("media.open_failed").to_string()),
                Err(err) => Err(locale::format(
                    "media.open_failed_detail",
                    &[("err", &err.to_string())],
                )),
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(locale::format(
                "media.program_missing",
                &[("program", program)],
            )),
            Err(err) => Err(locale::format(
                "media.open_failed_detail",
                &[("err", &err.to_string())],
            )),
        }
    }

    pub(crate) fn create_missing(
        &mut self,
        target: &runebook::WikiTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(id) = NoteId::parse(target.as_str()) else {
            self.set_notice(locale::format(
                "link.bad_name",
                &[("target", target.as_str())],
            ));
            cx.notify();
            return;
        };
        if !self.flush(cx) {
            cx.notify();
            return;
        }
        let body = format!("# {}\n", id.name());
        let Some(pane) = self.pane.as_mut() else {
            return;
        };
        if let Err(err) = pane.create_and_open(id, &body, window, cx) {
            pane.set_notice(err);
        }
        cx.notify();
    }

    pub(crate) fn set_notice(&mut self, notice: impl Into<String>) {
        if let Some(pane) = self.pane.as_mut() {
            pane.set_notice(notice);
        } else {
            self.banner = Some(notice.into());
        }
    }

    pub(crate) fn pick_vault(&mut self, must_be_new: bool, cx: &mut Context<Self>) {
        let prompt = if must_be_new {
            locale::text("empty.create")
        } else {
            locale::text("empty.open")
        };
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from(prompt)),
        });
        cx.spawn(async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next().map(Ok),
                Ok(Err(err)) => Some(Err(err.to_string())),
                _ => None,
            };
            this.update(cx, |this, cx| {
                match picked {
                    Some(Ok(path)) => this.pending_open = Some((path, must_be_new)),
                    Some(Err(err)) => this.banner = Some(err),
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
