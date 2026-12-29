use super::*;

impl Root {
    /// Look for a HiDock while this vault is open.
    ///
    /// One import runs at a time. A missing recorder ends the tick.
    /// A permission failure shows one notice.
    pub(crate) fn arm_hidock_watch(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.hidock_watch = self.hidock_watch.wrapping_add(1);
        let generation = self.hidock_watch;
        let gate = Arc::clone(&self.hidock_gate);
        self.arm_hidock_progress(generation, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let mut shown: Option<String> = None;
            cx.background_executor().timer(Duration::from_secs(2)).await;
            while let Some((root, model, access)) = this
                .update(cx, |this, _| {
                    if this.hidock_watch != generation {
                        return None;
                    }
                    this.pane.as_ref().map(|pane| {
                        (
                            pane.root().to_path_buf(),
                            pane.hidock_model(),
                            pane.archivist_access(),
                        )
                    })
                })
                .ok()
                .flatten()
            {
                let gate = Arc::clone(&gate);
                this.update(cx, |this, cx| this.hidock_begin(cx)).ok();
                let sync = cx
                    .background_executor()
                    .spawn(async move { gate.run(root, model, access) })
                    .await;
                this.update(cx, |this, cx| this.hidock_end(cx)).ok();
                let hidock::Sync::Done(outcome) = sync else {
                    cx.background_executor()
                        .timer(Duration::from_secs(30))
                        .await;
                    continue;
                };
                let text = hidock_notice(&outcome.report, outcome.cleaned, false);
                this.update(cx, |this, cx| {
                    let Some(text) = text else {
                        shown = None;
                        return;
                    };
                    if shown.as_deref() == Some(text.as_str()) {
                        return;
                    }
                    let Some(pane) = this.pane.as_mut() else {
                        return;
                    };
                    if pane.offer_notice(&text) {
                        shown = Some(text);
                        cx.notify();
                    }
                })
                .ok();
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
            }
        })
        .detach();
    }

    pub(crate) fn arm_hidock_progress(
        &self,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let gate = Arc::clone(&self.hidock_gate);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let name = gate.current_file();
                let keep = this
                    .update(cx, |this, cx| {
                        if this.hidock_watch != generation {
                            return false;
                        }
                        let Some(pane) = this.pane.as_mut() else {
                            return false;
                        };
                        if pane.hidock_file != name {
                            pane.hidock_file = name;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn hidock_begin(&mut self, cx: &mut Context<Self>) {
        self.hidock_jobs = self.hidock_jobs.saturating_add(1);
        self.show_hidock_spinner(cx);
    }

    pub(crate) fn hidock_end(&mut self, cx: &mut Context<Self>) {
        self.hidock_jobs = self.hidock_jobs.saturating_sub(1);
        self.show_hidock_spinner(cx);
    }

    pub(crate) fn show_hidock_spinner(&mut self, cx: &mut Context<Self>) {
        let busy = self.hidock_jobs > 0;
        let Some(pane) = self.pane.as_mut() else {
            return;
        };
        if pane.hidock_syncing == busy {
            return;
        }
        pane.hidock_syncing = busy;
        cx.notify();
    }

    /// Import from the connected HiDock once.
    pub(crate) fn sync_hidock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.pane.as_ref() else {
            return;
        };
        let root = pane.root().to_path_buf();
        let model = pane.hidock_model();
        let access = pane.archivist_access();
        let gate = Arc::clone(&self.hidock_gate);
        self.hidock_begin(cx);
        cx.spawn_in(window, async move |this, cx| {
            let sync = cx
                .background_executor()
                .spawn(async move { gate.run(root, model, access) })
                .await;
            this.update(cx, |this, cx| {
                this.hidock_end(cx);
                let Some(text) = (match sync {
                    hidock::Sync::Busy => None,
                    hidock::Sync::Done(outcome) => {
                        hidock_notice(&outcome.report, outcome.cleaned, true)
                    }
                }) else {
                    return;
                };
                this.set_notice(text);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
