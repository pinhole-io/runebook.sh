use super::*;

impl Root {
    pub(crate) fn new(last: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, {
            let weak = weak.clone();
            move |_, app| {
                weak.update(app, |this, cx| this.flush(cx)).ok();
                true
            }
        });

        let saved = AppConfig::load().ok().and_then(|config| config.dock_layout);
        let dock = crate::dock::install(weak, saved.as_deref(), window, cx);
        let mut root = Self {
            focus: cx.focus_handle(),
            banner: None,
            pane: None,
            dock,
            autosave_gen: 0,
            dock_save_gen: 0,
            tree_watch: 0,
            hidock_watch: 0,
            hidock_jobs: 0,
            hidock_gate: hidock::Gate::new(),
            pending_open: None,
        };
        if let Some(path) = last {
            root.open_path(path, false, window, cx);
        }
        root.focus.focus(window, cx);
        root
    }

    pub(crate) fn flush(&mut self, cx: &mut Context<Self>) -> bool {
        self.autosave_gen = self.autosave_gen.wrapping_add(1);
        match self.pane.as_mut() {
            Some(pane) => pane.flush_edits(cx),
            None => true,
        }
    }

    pub(crate) fn open_path(
        &mut self,
        path: PathBuf,
        must_be_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.flush(cx);
        let marker = path.join("runebook.toml");
        let vault = if marker.is_file() {
            if must_be_new {
                self.banner = Some(locale::format(
                    "vault.already",
                    &[("path", &path.display().to_string())],
                ));
                cx.notify();
                return;
            }
            match Vault::open(&path) {
                Ok(vault) => vault,
                Err(err) => {
                    self.banner = Some(err.to_string());
                    self.pane = None;
                    self.arm_tree_watch(window, cx);
                    cx.notify();
                    return;
                }
            }
        } else {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(locale::text("vault.fallback_name"));
            match Vault::create(&path, name) {
                Ok(vault) => {
                    if let Err(err) = vault.create_note(&welcome_id(), WELCOME)
                        && !matches!(err, Error::NoteExists { .. })
                    {
                        self.banner = Some(err.to_string());
                        cx.notify();
                        return;
                    }
                    vault
                }
                Err(err) => {
                    self.banner = Some(err.to_string());
                    cx.notify();
                    return;
                }
            }
        };

        match EditorPane::open(vault, window, cx) {
            Ok(pane) => {
                let saved = remember_vault(pane.root());
                self.banner = None;
                self.pane = Some(pane);
                if self.hidock_jobs > 0
                    && let Some(pane) = self.pane.as_mut()
                {
                    pane.hidock_syncing = true;
                }
                self.arm_tree_watch(window, cx);
                if let Err(err) = saved {
                    self.set_notice(locale::format(
                        "vault.save_failed",
                        &[("err", &err.to_string())],
                    ));
                }
            }
            Err(err) => {
                self.banner = Some(err.to_string());
                self.pane = None;
                self.arm_tree_watch(window, cx);
            }
        }
        cx.notify();
    }

    /// Read the vault on a timer so a change made outside the app shows up.
    ///
    /// A scan that started before the latest local edit is dropped.
    pub(crate) fn arm_tree_watch(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.arm_hidock_watch(window, cx);
        self.tree_watch = self.tree_watch.wrapping_add(1);
        let generation = self.tree_watch;
        let Some(root) = self.pane.as_ref().map(|pane| pane.root().to_path_buf()) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(TREE_POLL).await;
                let Some(base) = this
                    .update(cx, |this, _| {
                        if this.tree_watch != generation {
                            return None;
                        }
                        this.pane.as_ref().map(|pane| pane.file_stamp().clone())
                    })
                    .ok()
                    .flatten()
                else {
                    break;
                };
                let root = root.clone();
                let base_for_scan = base.clone();
                let scanned = cx
                    .background_executor()
                    .spawn(async move { pane::scan_vault(&root, &base_for_scan) })
                    .await;
                let keep = this
                    .update_in(cx, |this, window, cx| {
                        if this.tree_watch != generation {
                            return false;
                        }
                        let Some(pane) = this.pane.as_mut() else {
                            return false;
                        };
                        let changed = match scanned {
                            Ok(Some(refresh)) => {
                                pane.apply_disk_refresh(&base, refresh, window, cx)
                            }
                            Ok(None) => false,
                            Err(err) => pane.fail_disk_scan(err.to_string()),
                        };
                        if changed {
                            cx.notify();
                            pane::present_scan(window);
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

    pub(crate) fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let banner = self.banner.clone();
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        div()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .bg(background)
            .text_color(foreground)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_2xl().child(locale::text("brand.name")))
                            .child(div().text_color(muted).child(locale::text("brand.alpha"))),
                    )
                    .child(div().text_color(muted).child(locale::text("empty.body")))
                    .when_some(banner, |this, banner| {
                        this.child(div().text_color(danger).child(banner))
                    })
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("create-vault")
                                    .primary()
                                    .cursor_pointer()
                                    .icon(IconName::FolderPlus)
                                    .label(locale::text("empty.create"))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.pick_vault(true, cx);
                                    })),
                            )
                            .child(
                                Button::new("open-vault")
                                    .outline()
                                    .cursor_pointer()
                                    .icon(IconName::FolderOpen)
                                    .label(locale::text("empty.open"))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.pick_vault(false, cx);
                                    })),
                            ),
                    ),
            )
    }
}
