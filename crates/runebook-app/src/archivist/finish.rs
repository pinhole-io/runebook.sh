use super::*;

impl Panel {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Root>) -> Self {
        let draft = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(locale::text("archivist.placeholder"))
                .submit_on_enter(true)
                .auto_grow(1, 8)
        });
        Self {
            busy: false,
            lines: Vec::new(),
            live: LiveText::default(),
            live_rendered: RenderedMarkdown::default(),
            draft,
            log_scroll: ScrollHandle::new(),
            session: None,
            drop_session: false,
            discarded_turn: None,
            turn: 0,
            held: Vec::new(),
            files: Vec::new(),
            reading: false,
        }
    }

    /// Store the reply. Returns the vault changes from this turn.
    ///
    /// A stale `turn` leaves the panel unchanged.
    pub(crate) fn finish(&mut self, turn: u64, done: Turn) -> Vec<VaultChange> {
        if turn != self.turn {
            return Vec::new();
        }
        let discard = self.discarded_turn == Some(turn);
        self.discarded_turn = None;
        self.busy = false;
        self.live = LiveText::default();
        self.live_rendered = RenderedMarkdown::default();
        self.session = if self.drop_session || discard {
            self.drop_session = false;
            None
        } else {
            done.session
        };
        if discard {
            self.follow_log();
            return done.changes;
        }
        let empty = done.thinking.trim().is_empty() && done.body.trim().is_empty();
        if done.error.is_none() && empty {
            self.lines.push(Line::Archivist {
                thinking: SharedString::default(),
                body: SharedString::from(locale::text("archivist.no_text")),
            });
        } else if !empty {
            self.lines.push(Line::Archivist {
                thinking: SharedString::from(done.thinking),
                body: SharedString::from(done.body),
            });
        }
        if let Some(err) = done.error {
            self.lines.push(Line::Error(err));
        }
        self.follow_log();
        done.changes
    }
}
