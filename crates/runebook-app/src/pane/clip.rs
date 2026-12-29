use super::*;

impl EditorPane {
    pub(in super::super) fn clip_position(&self, href: &str) -> Duration {
        if self.is_loading(href) {
            return Duration::ZERO;
        }
        if let Some((seek_href, at)) = &self.seek_preview
            && seek_href == href
        {
            return *at;
        }
        if let Some(play) = &self.playback
            && play.href() == href
        {
            return play.position();
        }
        if let Some(hold) = &self.hold
            && hold.href == href
        {
            return hold.position;
        }
        Duration::ZERO
    }

    pub(in super::super) fn clip_duration(&self, href: &str) -> Duration {
        if let Some(play) = &self.playback
            && play.href() == href
            && !play.duration().is_zero()
        {
            return play.duration();
        }
        if let Some(hold) = &self.hold
            && hold.href == href
            && !hold.duration.is_zero()
        {
            return hold.duration;
        }
        match self.timings.get(href) {
            Some(TimingState::Ready(timing)) => timing.duration,
            _ => Duration::ZERO,
        }
    }

    pub(in super::super) fn has_timing(&self, href: &str) -> bool {
        self.timings.contains_key(href)
    }

    pub(in super::super) fn ensure_timing(&mut self, href: &str, cx: &mut Context<Root>) {
        if self.timings.contains_key(href) {
            return;
        }
        let Some(id) = self.open_note.clone() else {
            return;
        };
        let path = match self.vault.media_file(&id, href) {
            Ok(path) => path,
            Err(_) => {
                self.timings.insert(
                    href.to_string(),
                    TimingState::Ready(playback::ClipTiming::default()),
                );
                return;
            }
        };
        self.timings.insert(href.to_string(), TimingState::Pending);
        let href = href.to_string();
        let epoch = self.poster_epoch;
        cx.spawn(async move |this, cx| {
            let timing = cx
                .background_executor()
                .spawn(async move { playback::probe_timing(&path) })
                .await;
            this.update(cx, |root, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if pane.poster_epoch != epoch {
                    return;
                }
                pane.timings.insert(href, TimingState::Ready(timing));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(in super::super) fn begin_seek(&mut self, href: &str, ratio: f32) {
        self.place_seek(href, ratio, true);
    }

    pub(in super::super) fn move_seek(&mut self, href: &str, ratio: f32) {
        if self.seek_drag {
            self.place_seek(href, ratio, true);
        }
    }

    pub(in super::super) fn finish_seek(
        &mut self,
        href: &str,
        kind: ClipKind,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        if !self.seek_drag {
            return;
        }
        let Some((seek_href, at)) = self.seek_preview.clone() else {
            self.seek_drag = false;
            return;
        };
        if seek_href != href {
            self.seek_drag = false;
            self.seek_preview = None;
            return;
        }
        self.sync_picture_width(window);
        self.seek_clip(href, kind, at, window, cx);
    }

    pub(super) fn place_seek(&mut self, href: &str, ratio: f32, drag: bool) {
        let duration = self.clip_duration(href);
        if duration.is_zero() {
            return;
        }
        let at = duration.mul_f32(ratio.clamp(0.0, 1.0));
        self.seek_drag = drag;
        self.seek_preview = Some((href.to_string(), at));
    }

    pub(super) fn seek_clip(
        &mut self,
        href: &str,
        kind: ClipKind,
        at: Duration,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let playing = self.playing_href() == Some(href);
        self.seek_drag = false;
        self.seek_preview = None;
        let duration = self.clip_duration(href);
        let at = if duration.is_zero() {
            at
        } else {
            at.min(duration)
        };
        if playing && self.film.as_ref().is_some_and(|film| film.href == href) {
            self.end_playback(window, cx);
            self.start_video_clock(href, at, cx);
            return;
        }
        if playing {
            self.end_playback(window, cx);
            self.start_clip(href, kind, at, cx);
            return;
        }
        self.hold = Some(ClipHold {
            href: href.to_string(),
            position: at,
            duration,
        });
        if self.film.as_ref().is_some_and(|film| film.href == href) {
            return;
        }
        self.grab_still(href, at, cx);
    }

    pub(super) fn grab_still(&mut self, href: &str, at: Duration, cx: &mut Context<Root>) {
        let Some(id) = self.open_note.clone() else {
            return;
        };
        let path = match self.vault.media_file(&id, href) {
            Ok(path) => path,
            Err(_) => return,
        };
        let href = href.to_string();
        let epoch = self.poster_epoch;
        let width = self.picture_width;
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move { playback::poster_jpeg(&path, at, width) })
                .await;
            this.update(cx, |root, cx| {
                let Some(pane) = root.pane.as_mut() else {
                    return;
                };
                if pane.poster_epoch != epoch {
                    return;
                }
                let Some(bytes) = bytes else {
                    return;
                };
                pane.posters.insert(
                    href,
                    PosterState::Ready(Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes))),
                );
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn start_clip(
        &mut self,
        href: &str,
        kind: ClipKind,
        at: Duration,
        cx: &mut Context<Root>,
    ) {
        if kind == ClipKind::Video {
            self.begin_film(href, at, cx);
            return;
        }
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
        match playback::start(&path, href.to_string(), kind, at, self.media_muted) {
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
}
