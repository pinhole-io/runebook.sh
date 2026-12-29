use super::*;

pub(super) fn search_field(
    input: &gpui_kit::Entity<InputState>,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    // Large padding is 10px. This field uses the footer pad, so the text sits nearer the border.
    // `Input::h` stores a multiline height and leaves a one-line field alone.
    // The style height is applied after the size height, so this one wins.
    let pad_y = FOOTER_PAD_Y;
    let height = cx.theme().font_size * 1.25 + pad_y + pad_y + px(2.);
    let field = gpui_kit::Styled::py(
        gpui_kit::Styled::h(
            Input::new(input)
                .large()
                .cleanable(true)
                .prefix(IconName::Search)
                .w_full(),
            height,
        ),
        pad_y,
    );
    div()
        .id("vault-search")
        .px_2()
        .py_1()
        .flex_shrink_0()
        .on_action(on_root(&view, |this, _: &Escape, window, cx| {
            cx.stop_propagation();
            if let Some(pane) = this.pane.as_mut() {
                pane.clear_search(window, cx);
            }
            cx.notify();
        }))
        .child(field)
}

pub(super) fn search_hit(
    hit: &runebook::SearchHit,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let id = hit.id.clone();
    let name = hit.id.name().to_string();
    let excerpt = hit.excerpt.clone();
    let muted = cx.theme().muted_foreground;
    let hover = cx.theme().sidebar_accent;
    let key = SharedString::from(format!("search-hit-{}", id.as_str()));
    div()
        .id(key)
        .px_2()
        .py_1()
        .min_h(px(28.))
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .child(name),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .child(excerpt),
        )
        .on_click(on_root(&view, move |this, _: &ClickEvent, window, cx| {
            this.open_note(id.clone(), window, cx);
        }))
}

pub(super) fn search_status(text: &'static str, cx: &App) -> impl IntoElement {
    div()
        .px_2()
        .py_1()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

pub(super) fn vault_heading(pane: &EditorPane, cx: &App) -> impl IntoElement {
    let border = cx.theme().sidebar_border;
    panel_header(div().id("vault-heading").px_2().gap_2(), border)
        .on_mouse_down(MouseButton::Left, |_, window, _| {
            window.start_window_move();
        })
        .child(
            img(super::super::view::vault_mark())
                .h(px(18.))
                .w(px(16.))
                .flex_shrink_0(),
        )
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .child(pane.vault.name().to_string()),
        )
}

pub(super) fn header_rule(border: gpui_kit::Hsla) -> impl IntoElement {
    div().h(px(16.)).w(px(1.)).flex_shrink_0().bg(border)
}

pub(in super::super) fn note_icon(kind: NoteKind) -> IconName {
    match kind {
        NoteKind::Book => IconName::FileText,
        NoteKind::Speech => IconName::Mic,
        NoteKind::Sight => IconName::Video,
        NoteKind::Research => IconName::Search,
    }
}

/// Right-click menu that shows the folder in Finder.
///
/// The shell `open` command returns at once. A spawn error uses the notice line.
#[cfg(target_os = "macos")]
pub(super) fn folder_finder_menu(
    row: impl gpui_kit::InteractiveElement + gpui_kit::ParentElement + gpui_kit::Styled,
    folder: runebook::FolderId,
    view: WeakEntity<Root>,
) -> impl IntoElement {
    row.context_menu(move |menu, _, _| {
        let folder = folder.clone();
        let view = view.clone();
        menu.item(
            PopupMenuItem::new(locale::text("tree.open_in_finder")).on_click(on_root(
                &view,
                move |this, _: &ClickEvent, _, cx| {
                    let Some(pane) = this.pane.as_ref() else {
                        return;
                    };
                    let path = super::super::folder_on_disk(pane.root(), &folder);
                    if let Err(err) = crate::markdown_view::spawn_desktop_open(&path) {
                        this.set_notice(locale::format(
                            "tree.open_finder_failed",
                            &[("err", &err.to_string())],
                        ));
                        cx.notify();
                    }
                },
            )),
        )
    })
}

pub(super) fn rename_input<'a>(
    prompt: Option<&'a Prompt>,
    target: &TreeSelection,
) -> Option<&'a gpui_kit::Entity<InputState>> {
    let Prompt::Rename { input, action } = prompt?;
    let hit = match (action, target) {
        (NameAction::RenameNote(id), TreeSelection::Note(current)) => id == current,
        (NameAction::RenameFolder(id), TreeSelection::Folder(current)) => id == current,
        _ => false,
    };
    hit.then_some(input)
}

pub(super) fn row_label(
    key: &str,
    name: String,
    renaming: Option<&gpui_kit::Entity<InputState>>,
) -> impl IntoElement {
    if let Some(input) = renaming {
        div()
            .id(SharedString::from(format!("rename-field-{key}")))
            .flex_1()
            .min_w(px(0.))
            .on_click(|_: &ClickEvent, _, cx| {
                cx.stop_propagation();
            })
            .child(Input::new(input).small().w_full())
            .into_any_element()
    } else {
        div()
            .flex_1()
            .min_w(px(0.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_middle()
            .child(name)
            .into_any_element()
    }
}

pub(super) fn rename_keys<E>(row: E, view: WeakEntity<Root>) -> E
where
    E: gpui_kit::StatefulInteractiveElement,
{
    row.on_action(on_root(&view, |this, _: &Enter, window, cx| {
        cx.stop_propagation();
        if let Some(pane) = this.pane.as_mut() {
            pane.submit_prompt(window, cx);
        }
        cx.notify();
    }))
    .on_action(on_root(&view, |this, _: &Escape, _, cx| {
        cx.stop_propagation();
        if let Some(pane) = this.pane.as_mut() {
            pane.cancel_prompt();
        }
        cx.notify();
    }))
}

pub(super) fn folder_toggle(
    key: &str,
    folded: bool,
    folder: runebook::FolderId,
    view: WeakEntity<Root>,
) -> impl IntoElement {
    let icon = if folded {
        IconName::ChevronRight
    } else {
        IconName::ChevronDown
    };
    div()
        .id(SharedString::from(format!("collapse-{key}")))
        .flex_shrink_0()
        .cursor_pointer()
        .child(icon)
        .on_click(on_root(&view, move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            if let Some(pane) = this.pane.as_mut() {
                pane.toggle_folder(folder.clone());
            }
            cx.notify();
        }))
}
