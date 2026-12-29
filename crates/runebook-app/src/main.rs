//! Desktop window for a Runebook vault.
//!
//! The core crate owns files and wiki links. This binary only draws them.

mod archivist;
mod capture;
mod chrome;
mod dock;
mod finder;
mod hidock;
mod http;
mod icon;
mod keys;
mod launch;
mod locale;
mod markdown_view;
mod math;
mod mermaid;
mod models;
mod pane;
mod playback;
mod theme;
mod vscode_theme;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, TitleBar};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, ClickEvent, Context, Entity, FocusHandle, PathPromptOptions, Pixels, Render,
    SharedString, WeakEntity, Window, WindowBounds, WindowDecorations, WindowOptions, div, px,
    size,
};
use runebook::{AppConfig, Error, NoteId, Vault};

use crate::pane::EditorPane;

mod hidock_arm;
mod path_watch;
mod schedule;

gpui_kit::actions!(
    runebook,
    [SaveNote, NewNote, OpenVault, ToggleNoteView, InsertTask]
);

const WELCOME: &str = "\
# Welcome

This is your Runebook vault.

The window shows the rendered note. Use the edit icon to change the source.

A wiki link looks like [[inbox]]. Click a missing link to create that note.
";

/// How often the file tree reads the vault for changes made outside the app.
const TREE_POLL: Duration = Duration::from_millis(500);

fn main() {
    let requested = match launch::vault_path(std::env::args_os()) {
        Ok(path) => path,
        Err(message) => {
            eprintln!("runebook: {message}");
            std::process::exit(2);
        }
    };
    // On Windows the child view stays blank while DirectComposition owns the window.
    #[cfg(target_os = "windows")]
    // SAFETY: GPUI has not started, and this process has not spawned a thread
    // that reads the variable. The assignment happens once, before `run`.
    unsafe {
        std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "true");
    }
    let app = gpui_kit::application();
    app.with_assets(gpui_kit::assets::AllAssets)
        .with_http_client(http::client())
        .run(|cx| {
            gpui_kit::init(cx);
            let config = AppConfig::load().unwrap_or_default();
            keys::apply(cx, &config.keys);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
            locale::activate(&config.locale);
            let last = requested.or(config.last_vault.clone());
            let saved_theme = config.theme.clone();
            let text_size = config.text_size;
            #[cfg(target_os = "linux")]
            icon::install();
            #[cfg(target_os = "macos")]
            finder::install();
            let window_icon = icon::rgba();
            gpui_kit::open_window(
                WindowOptions {
                    app_id: Some(icon::APP_ID.to_string()),
                    icon: window_icon,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_decorations: Some(WindowDecorations::Client),
                    ..TitleBar::window_options()
                },
                cx,
                move |window, cx| {
                    let chosen = theme::catalog().resolve(&saved_theme).clone();
                    theme::apply(&chosen, cx);
                    theme::apply_text_size(text_size, cx);
                    cx.new(|cx| Root::new(last, window, cx))
                },
            )
            .expect("open the Runebook window");
        });
}

pub(crate) fn on_root<E: 'static>(
    view: &WeakEntity<Root>,
    f: impl Fn(&mut Root, &E, &mut Window, &mut Context<Root>) + 'static,
) -> impl Fn(&E, &mut Window, &mut App) + 'static {
    let view = view.clone();
    move |event, window, cx| {
        view.update(cx, |root, cx| f(root, event, window, cx)).ok();
    }
}

fn hidock_notice(report: &runebook_hidock::Report, cleaned: usize, manual: bool) -> Option<String> {
    if report.permission {
        return Some(locale::text("hidock.permission").to_string());
    }
    if let Some(message) = &report.message {
        return Some(message.clone());
    }
    if !manual {
        return None;
    }
    if !report.connected {
        return Some(locale::text("hidock.missing").to_string());
    }
    if report.notes.is_empty() && cleaned > 0 {
        return Some(if cleaned == 1 {
            locale::text("hidock.cleaned_one").to_string()
        } else {
            locale::format("hidock.cleaned", &[("count", &cleaned.to_string())])
        });
    }
    match report.notes.len() {
        0 => Some(locale::text("hidock.none").to_string()),
        1 => Some(locale::text("hidock.imported_one").to_string()),
        count => Some(locale::format(
            "hidock.imported",
            &[("count", &count.to_string())],
        )),
    }
}

fn welcome_id() -> NoteId {
    NoteId::parse("welcome").expect("welcome is one safe path segment")
}

struct Root {
    focus: FocusHandle,
    banner: Option<String>,
    pane: Option<EditorPane>,
    dock: Entity<crate::dock::Columns>,
    autosave_gen: u64,
    dock_save_gen: u64,
    tree_watch: u64,
    hidock_watch: u64,
    hidock_jobs: u32,
    hidock_gate: Arc<hidock::Gate>,
    pending_open: Option<(PathBuf, bool)>,
}

fn remember_vault(path: &std::path::Path) -> runebook::Result<()> {
    let mut config = AppConfig::load().unwrap_or_default();
    config.last_vault = Some(path.to_path_buf());
    config.save()
}

/// Load the user config, change one field, and write it back.
pub(crate) fn save_setting(change: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
    let mut config = AppConfig::load().map_err(|err| err.to_string())?;
    change(&mut config);
    config.save().map_err(|err| err.to_string())
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((path, must_be_new)) = self.pending_open.take() {
            let view = cx.weak_entity();
            window.defer(cx, move |window, app| {
                view.update(app, |this, cx| {
                    this.open_path(path, must_be_new, window, cx);
                })
                .ok();
            });
        }

        let view = cx.weak_entity();
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        let title = TitleBar::new().h(px(40.)).bg(background).on_close_window({
            let view = view.clone();
            move |_, window, cx| {
                view.update(cx, |this, cx| {
                    this.flush(cx);
                })
                .ok();
                window.remove_window();
            }
        });
        let body = if self.pane.is_some() {
            div()
                .flex_1()
                .h_full()
                .min_h(px(0.))
                .min_w(px(0.))
                .child(self.dock.clone())
                .into_any_element()
        } else {
            self.welcome(cx).into_any_element()
        };
        let status = self
            .pane
            .as_ref()
            .map(|pane| pane::status_bar(pane, cx).into_any_element());

        div()
            .id("runebook")
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .text_color(foreground)
            .track_focus(&self.focus)
            .key_context("Runebook")
            .on_action(cx.listener(|this, _: &SaveNote, _, cx| {
                this.flush(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewNote, window, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.begin_create_note(window, cx);
                } else {
                    this.banner = Some(locale::text("vault.open_first").to_string());
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenVault, _, cx| {
                this.pick_vault(false, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleNoteView, window, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.toggle_note_view(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &InsertTask, window, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.begin_task(window, cx);
                } else {
                    this.banner = Some(locale::text("vault.open_first").to_string());
                }
                cx.notify();
            }))
            .when(
                cfg!(not(target_os = "linux")) || self.pane.is_none(),
                |column| column.child(title),
            )
            .child(body)
            .children(status)
    }
}
