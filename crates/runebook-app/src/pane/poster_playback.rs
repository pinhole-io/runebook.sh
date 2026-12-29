use super::*;

impl EditorPane {
    /// True when a still preview was already requested for `href`.
    pub(in super::super) fn poster_started(&self, href: &str) -> bool {
        self.posters.contains_key(href)
    }

    /// Load the first frame of `href` so the preview can show it before play.
    pub(in super::super) fn request_poster(&mut self, href: &str, cx: &mut Context<Root>) {
        if self.posters.contains_key(href) {
            return;
        }
        let Some(id) = self.open_note.clone() else {
            return;
        };
        let path = match self.vault.media_file(&id, href) {
            Ok(path) => path,
            Err(_) => {
                self.posters.insert(href.to_string(), PosterState::Missing);
                return;
            }
        };
        self.posters.insert(href.to_string(), PosterState::Pending);
        let href = href.to_string();
        let epoch = self.poster_epoch;
        let width = self.picture_width;
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move { playback::poster_jpeg(&path, Duration::ZERO, width) })
                .await;
            this.update(cx, |root, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                pane.store_poster(epoch, href, bytes);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn store_poster(&mut self, epoch: u64, href: String, bytes: Option<Vec<u8>>) {
        if self.poster_epoch != epoch {
            return;
        }
        if matches!(self.posters.get(&href), Some(PosterState::Ready(_))) {
            return;
        }
        let Some(bytes) = bytes else {
            self.posters.insert(href, PosterState::Missing);
            return;
        };
        self.posters.insert(
            href,
            PosterState::Ready(Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes))),
        );
    }

    /// Remember the note width so a later still uses the same scale.
    pub(in super::super) fn sync_picture_width(&mut self, window: &Window) {
        self.picture_width = note_frame_width(window);
    }

    /// Stop the speaker. The decoded frames stay until the note changes.
    pub(super) fn end_playback(&mut self, _window: &mut Window, _cx: &mut Context<Root>) {
        self.playback_watch = self.playback_watch.wrapping_add(1);
        self.playback.take();
    }

    pub(super) fn pause_playback(&mut self, window: &mut Window, cx: &mut Context<Root>) {
        let Some(play) = self.playback.as_ref() else {
            return;
        };
        let hold = ClipHold {
            href: play.href().to_string(),
            position: play.position(),
            duration: play.duration(),
        };
        self.end_playback(window, cx);
        self.hold = Some(hold);
    }

    pub(super) fn dismiss_media(&mut self, window: &mut Window, cx: &mut Context<Root>) {
        let href = self.film.as_ref().map(|film| film.href.clone());
        let position = href.as_deref().map(|href| self.clip_position(href));
        self.cancel_load();
        self.end_playback(window, cx);
        let poster = position.and_then(|position| self.poster_from_film(position));
        self.drop_film(window);
        self.hold = None;
        self.seek_drag = false;
        self.seek_preview = None;
        self.timings.clear();
        self.posters.clear();
        self.poster_epoch = self.poster_epoch.wrapping_add(1);
        if let Some((href, image)) = poster {
            self.posters.insert(href, PosterState::Ready(image));
        }
    }

    pub(super) fn cancel_load(&mut self) {
        if let Some(stop) = self.load_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if self.loading.take().is_some() {
            self.playback_watch = self.playback_watch.wrapping_add(1);
        }
    }

    pub(super) fn drop_film(&mut self, window: &mut Window) {
        if let Some(film) = self.film.take() {
            drop_frames(film.frames, window);
        }
    }

    pub(super) fn poster_from_film(&self, position: Duration) -> Option<(String, Arc<Image>)> {
        let film = self.film.as_ref()?;
        let slot = playback::frame_slot(position, film.interval, film.frames.len())?;
        let image = Arc::new(Image::from_bytes(
            ImageFormat::Jpeg,
            film.frames[slot].jpeg.clone(),
        ));
        Some((film.href.clone(), image))
    }

    /// The href of the clip that is playing, when one is playing.
    pub(in super::super) fn playing_href(&self) -> Option<&str> {
        self.playback.as_ref().map(playback::Playback::href)
    }

    /// The decoded frame for `href`, when that clip is loaded and not still loading.
    pub(in super::super) fn live_picture(&self, href: &str) -> Option<Arc<RenderImage>> {
        if self.is_loading(href) {
            return None;
        }
        let position = self.clip_position(href);
        let film = self.film.as_ref()?;
        if film.href != href {
            return None;
        }
        let slot = playback::frame_slot(position, film.interval, film.frames.len())?;
        Some(Arc::clone(&film.frames[slot].image))
    }

    /// True while `href` is reading and decoding frames.
    pub(in super::super) fn is_loading(&self, href: &str) -> bool {
        self.loading.as_deref() == Some(href)
    }

    /// Width divided by height for the loaded frames of `href`.
    pub(in super::super) fn film_ratio(&self, href: &str) -> Option<f32> {
        let film = self.film.as_ref()?;
        if film.href != href {
            return None;
        }
        let frame = film.frames.first()?;
        playback::jpeg_ratio(&frame.jpeg)
    }

    /// Play, pause, or resume `href`. Pause holds the place.
    pub(in super::super) fn toggle_playback(
        &mut self,
        href: &str,
        kind: ClipKind,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        self.sync_picture_width(window);
        if self.is_loading(href) {
            self.cancel_load();
            return;
        }
        if self.playing_href() == Some(href) {
            self.pause_playback(window, cx);
            return;
        }
        let at = if self.hold.as_ref().is_some_and(|hold| hold.href == href) {
            let hold = self.hold.take().expect("hold");
            resume_point(&hold)
        } else {
            self.hold = None;
            Duration::ZERO
        };
        if self.playing_href().is_some() {
            self.end_playback(window, cx);
        }
        if self.film.as_ref().is_some_and(|film| film.href != href) {
            self.drop_film(window);
        }
        if kind == ClipKind::Video && self.film.as_ref().is_some_and(|film| film.href == href) {
            self.start_video_clock(href, at, cx);
            return;
        }
        self.start_clip(href, kind, at, cx);
    }

    pub(in super::super) fn media_muted(&self) -> bool {
        self.media_muted
    }

    pub(in super::super) fn toggle_mute(&mut self) {
        self.media_muted = !self.media_muted;
        if let Some(play) = &self.playback {
            play.set_muted(self.media_muted);
        }
    }

    pub(super) fn begin_film(&mut self, href: &str, at: Duration, cx: &mut Context<Root>) {
        self.cancel_load();
        self.playback_watch = self.playback_watch.wrapping_add(1);
        let watch = self.playback_watch;
        let Some(id) = self.open_note.clone() else {
            self.notice = Some(locale::text("media.open_note").to_string());
            return;
        };
        let path = match self.vault.media_file(&id, href) {
            Ok(path) => path,
            Err(_) => {
                self.notice = Some(locale::text("media.open_failed").to_string());
                return;
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.load_stop = Some(Arc::clone(&stop));
        self.loading = Some(href.to_string());
        let href = href.to_string();
        let width = self.picture_width;
        let renderer = cx.svg_renderer();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { playback::load_film(&path, width, renderer, &stop) })
                .await;
            this.update_in(cx, |root, window, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if pane.playback_watch != watch {
                    if let Ok(film) = loaded {
                        drop_frames(film.frames, window);
                    }
                    return;
                }
                pane.loading = None;
                pane.load_stop = None;
                match loaded {
                    Ok(loaded) if loaded.frames.is_empty() => {
                        pane.notice = Some(locale::text("media.open_failed").to_string());
                    }
                    Ok(loaded) => {
                        let mut timing = loaded.timing;
                        timing.duration = loaded.duration;
                        pane.film = Some(Film {
                            href: href.clone(),
                            interval: playback::frame_interval(timing.fps),
                            timing,
                            frames: loaded.frames,
                        });
                        pane.start_video_clock(&href, at, cx);
                    }
                    Err(err) => pane.notice = Some(err),
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn start_video_clock(&mut self, href: &str, at: Duration, cx: &mut Context<Root>) {
        let Some(timing) = self
            .film
            .as_ref()
            .filter(|film| film.href == href)
            .map(|film| film.timing)
        else {
            self.begin_film(href, at, cx);
            return;
        };
        self.hold = None;
        self.playback_watch = self.playback_watch.wrapping_add(1);
        let watch = self.playback_watch;
        let Some(id) = self.open_note.clone() else {
            self.notice = Some(locale::text("media.open_note").to_string());
            return;
        };
        let path = match self.vault.media_file(&id, href) {
            Ok(path) => path,
            Err(_) => {
                self.notice = Some(locale::text("media.open_failed").to_string());
                return;
            }
        };
        match playback::start_video(&path, href.to_string(), at, self.media_muted, timing) {
            Ok(started) => {
                let href = started.playback.href().to_string();
                self.timings
                    .insert(href.clone(), TimingState::Ready(started.playback.timing()));
                self.notice = started.notice;
                self.playback = Some(started.playback);
                self.watch_playback(href, watch, cx);
            }
            Err(err) => self.notice = Some(err),
        }
    }

    pub(super) fn watch_playback(&self, href: String, watch: u64, cx: &mut Context<Root>) {
        cx.spawn(async move |this, cx| {
            loop {
                let keep = this
                    .update_in(cx, |root, window, cx| {
                        let Some(pane) = root.pane.as_mut() else {
                            return false;
                        };
                        let keep = pane.poll_playback(&href, watch, window, cx);
                        cx.notify();
                        keep
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
            }
        })
        .detach();
    }

    pub(super) fn poll_playback(
        &mut self,
        href: &str,
        watch: u64,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> bool {
        let finished = {
            let Some(play) = self.playback.as_mut() else {
                return false;
            };
            if self.playback_watch != watch || play.href() != href {
                return false;
            }
            play.finished()
        };
        if finished {
            self.pause_playback(window, cx);
            if let Some(hold) = &mut self.hold
                && !hold.duration.is_zero()
            {
                hold.position = hold.duration;
            }
            return false;
        }
        true
    }

    /// Resolve a media link in the open note.
    pub(in super::super) fn media_path(&self, href: &str) -> Result<std::path::PathBuf, String> {
        let Some(id) = self.open_note.as_ref() else {
            return Err(locale::text("media.open_note").to_string());
        };
        self.vault
            .media_file(id, href)
            .map_err(|err| err.to_string())
    }

    pub(in super::super) fn index(&self) -> &VaultIndex {
        &self.index
    }

    pub(in super::super) fn set_notice(&mut self, notice: impl Into<String>) {
        self.notice = Some(notice.into());
    }
}
