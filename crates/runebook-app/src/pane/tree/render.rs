#[cfg(target_os = "macos")]
use super::search_folder::folder_finder_menu;
use super::search_folder::{
    folder_toggle, header_rule, rename_input, rename_keys, row_label, search_hit, search_status,
};
use super::*;

pub(super) fn file_list(
    pane: &EditorPane,
    entries: &[runebook::TreeEntry],
    selected: &TreeSelection,
    query_live: bool,
    view: WeakEntity<Root>,
    cx: &App,
) -> impl IntoElement {
    let collapsed = &pane.collapsed;
    let prompt = pane.prompt.as_ref();
    let capture = row_capture(pane);
    div()
        .id("file-list")
        .flex_1()
        .min_h(px(0.))
        .py_1()
        .when(!query_live, |list| {
            list.can_drop(|value, _, _| {
                value
                    .downcast_ref::<NoteMove>()
                    .is_some_and(|drag| !drag.id.parent().is_root())
            })
            .on_drop(on_root(&view, |this, drag: &NoteMove, _, cx| {
                if let Some(pane) = this.pane.as_mut() {
                    pane.move_note(&drag.id, &runebook::FolderId::root());
                }
                cx.notify();
            }))
            .children(entries.iter().cloned().map(|entry| {
                render_entry(
                    entry,
                    0,
                    &TreeFrame {
                        selected,
                        collapsed,
                        prompt,
                        capture: capture.as_ref(),
                        view: view.clone(),
                    },
                    cx,
                )
            }))
        })
        .when(query_live, |list| {
            let empty = pane.search_hits.is_empty();
            let truncated = pane.search_truncated;
            list.children(
                pane.search_hits
                    .iter()
                    .map(|hit| search_hit(hit, view.clone(), cx)),
            )
            .when(empty, |list| {
                list.child(search_status(locale::text("search.none"), cx))
            })
            .when(truncated, |list| {
                list.child(search_status(locale::text("search.more"), cx))
            })
        })
        .overflow_y_scrollbar()
}

pub(super) fn create_actions(view: WeakEntity<Root>, cx: &App) -> impl IntoElement {
    let border = cx.theme().sidebar_border;
    div()
        .id("tree-header")
        .w_full()
        .min_h(crate::chrome::FOOTER_ROW_HEIGHT)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_2()
        .pl(px(8.))
        .pr_2()
        .overflow_hidden()
        .border_b_1()
        .border_color(border)
        .child(
            Button::new("new-note")
                .ghost()
                .small()
                .flex_shrink_0()
                .cursor_pointer()
                .icon(IconName::FilePlus)
                .accessibility_label(locale::text("toolbar.new_note"))
                .tooltip_with_action(locale::text("toolbar.new_note"), &NewNote, None)
                .on_click(|_: &ClickEvent, window, cx| {
                    window.dispatch_action(Box::new(NewNote), cx);
                }),
        )
        .child(header_rule(border))
        .child(
            Button::new("new-folder")
                .ghost()
                .small()
                .flex_shrink_0()
                .cursor_pointer()
                .icon(IconName::FolderPlus)
                .accessibility_label(locale::text("toolbar.new_folder"))
                .tooltip(locale::text("toolbar.new_folder"))
                .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                    if let Some(pane) = this.pane.as_mut() {
                        pane.begin_create_folder(window, cx);
                    }
                    cx.notify();
                })),
        )
        .child(header_rule(border))
        .child(
            Button::new("refresh-files")
                .ghost()
                .small()
                .flex_shrink_0()
                .cursor_pointer()
                .icon(IconName::RefreshCw)
                .accessibility_label(locale::text("toolbar.refresh"))
                .tooltip(locale::text("toolbar.refresh"))
                .on_click(on_root(&view, |this, _: &ClickEvent, window, cx| {
                    if let Some(pane) = this.pane.as_mut() {
                        pane.refresh_from_disk(window, cx);
                    }
                    cx.notify();
                })),
        )
}

pub(super) struct TreeFrame<'a> {
    pub(super) selected: &'a TreeSelection,
    pub(super) collapsed: &'a std::collections::HashSet<runebook::FolderId>,
    pub(super) prompt: Option<&'a Prompt>,
    pub(super) capture: Option<&'a (runebook::NoteId, RowCapture)>,
    pub(super) view: WeakEntity<Root>,
}

pub(super) fn render_entry(
    entry: runebook::TreeEntry,
    depth: usize,
    frame: &TreeFrame<'_>,
    cx: &App,
) -> gpui_kit::AnyElement {
    let selected = frame.selected;
    let collapsed = frame.collapsed;
    let prompt = frame.prompt;
    let capture = frame.capture;
    let view = frame.view.clone();
    let pad = px(8.0 + depth as f32 * 12.0);
    let sidebar = cx.theme().sidebar;
    let accent = cx.theme().sidebar_accent;
    let foreground = cx.theme().sidebar_foreground;
    let accent_foreground = cx.theme().sidebar_accent_foreground;
    match entry {
        runebook::TreeEntry::Folder { id, name, children } => {
            let open = matches!(selected, TreeSelection::Folder(current) if current == &id);
            let folded = collapsed.contains(&id);
            let key = format!("folder-{}", id.as_str());
            let folder_id = id.clone();
            let renaming = rename_input(prompt, &TreeSelection::Folder(id.clone()));
            let select_id = folder_id.clone();
            let row = div()
                .id(SharedString::from(key.clone()))
                .group(SharedString::from(format!("row-{key}")))
                .pl(pad)
                .pr_2()
                .min_h(px(28.))
                .w_full()
                .min_w(px(0.))
                .flex()
                .items_center()
                .gap_2()
                .bg(if open { accent } else { sidebar })
                .text_color(if open { accent_foreground } else { foreground })
                .cursor_pointer()
                .child(folder_toggle(&key, folded, folder_id.clone(), view.clone()))
                .child(if folded {
                    IconName::Folder
                } else {
                    IconName::FolderOpen
                })
                .child(row_label(&key, name, renaming))
                .when(renaming.is_none(), |row| {
                    let select_id = select_id.clone();
                    row.child(row_actions(
                        &key,
                        open,
                        TreeSelection::Folder(id),
                        view.clone(),
                        cx,
                    ))
                    .on_click(on_root(
                        &view,
                        move |this, _: &ClickEvent, _, cx| {
                            if let Some(pane) = this.pane.as_mut() {
                                pane.select_tree_folder(select_id.clone());
                            }
                            cx.notify();
                        },
                    ))
                })
                .when(renaming.is_some(), |row| rename_keys(row, view.clone()))
                .can_drop({
                    let folder = folder_id.clone();
                    move |value, _, _| {
                        value
                            .downcast_ref::<NoteMove>()
                            .is_some_and(|drag| drag.id.parent() != folder)
                    }
                })
                .drag_over::<NoteMove>(|style, _, _, cx| style.bg(cx.theme().sidebar_accent))
                .on_drop({
                    let folder = folder_id.clone();
                    on_root(&view, move |this, drag: &NoteMove, _, cx| {
                        if let Some(pane) = this.pane.as_mut() {
                            pane.move_note(&drag.id, &folder);
                        }
                        cx.notify();
                    })
                });
            #[cfg(target_os = "macos")]
            let row = folder_finder_menu(row, folder_id, view.clone());
            div()
                .child(row)
                .when(!folded, |row| {
                    row.children(
                        children
                            .into_iter()
                            .map(|child| render_entry(child, depth + 1, frame, cx)),
                    )
                })
                .into_any_element()
        }
        runebook::TreeEntry::Note { id, name, kind } => {
            let open = matches!(selected, TreeSelection::Note(current) if current == &id);
            let key = format!("note-{}", id.as_str());
            let note_id = id.clone();
            let renaming = rename_input(prompt, &TreeSelection::Note(id.clone()));
            let live =
                capture.and_then(|(note, kind_capture)| (note == &id).then_some(*kind_capture));
            div()
                .id(SharedString::from(key.clone()))
                .group(SharedString::from(format!("row-{key}")))
                .pl(pad)
                .pr_2()
                .min_h(px(28.))
                .w_full()
                .min_w(px(0.))
                .flex()
                .items_center()
                .gap_2()
                .bg(if open { accent } else { sidebar })
                .text_color(if open { accent_foreground } else { foreground })
                .cursor_pointer()
                .child(match live {
                    Some(kind_capture) => {
                        record_mark(kind_capture, &key, view.clone(), cx).into_any_element()
                    }
                    None => note_icon(kind).into_any_element(),
                })
                .child(row_label(&key, name, renaming))
                .when(renaming.is_none(), |row| {
                    row.child(row_actions(
                        &key,
                        open,
                        TreeSelection::Note(id),
                        view.clone(),
                        cx,
                    ))
                    .on_drag(
                        NoteMove {
                            id: note_id.clone(),
                        },
                        |drag, _, _, cx| {
                            let text = SharedString::from(drag.id.name());
                            cx.new(|_| DragChip { text })
                        },
                    )
                    .on_click(on_root(
                        &view,
                        move |this, _: &ClickEvent, window, cx| {
                            this.open_note(note_id.clone(), window, cx);
                        },
                    ))
                })
                .when(renaming.is_some(), |row| rename_keys(row, view.clone()))
                .into_any_element()
        }
    }
}

#[derive(Clone)]
pub(super) struct NoteMove {
    pub(super) id: runebook::NoteId,
}

pub(super) struct DragChip {
    pub(super) text: SharedString,
}

impl Render for DragChip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(cx.theme().sidebar_accent)
            .text_color(cx.theme().sidebar_accent_foreground)
            .child(self.text.clone())
    }
}
