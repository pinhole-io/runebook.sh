use super::detail::text_key;
use super::inline::data_image;
use super::*;

pub(super) fn render_footnote(
    node: &MarkdownNode,
    images: &Arc<Option<ImageRoots>>,
    cx: &mut App,
) -> gpui_kit::AnyElement {
    let Some(note) = node.data::<Footnote>() else {
        return div().into_any_element();
    };
    let link = cx.theme().link;
    let id = note.id.clone();
    let body = note.body.clone();
    let key = text_key(&format!("{id}\n{body}"));
    let border = cx.theme().border;
    div()
        .w_full()
        .min_w(px(0.))
        .mt_2()
        .pt_2()
        .border_t_1()
        .border_color(border)
        .flex()
        .items_start()
        .gap_2()
        .child(div().text_base().text_color(link).child(id))
        .when(!body.trim().is_empty(), |row| {
            row.child(
                div().flex_1().min_w(px(0.)).child(
                    view(
                        SharedString::from(format!("md-fn-{key}")),
                        body,
                        images.as_ref().clone(),
                        false,
                        cx,
                    )
                    .selectable(false),
                ),
            )
        })
        .into_any_element()
}

pub(super) fn render_deflist(
    node: &MarkdownNode,
    images: &Arc<Option<ImageRoots>>,
    cx: &mut App,
) -> gpui_kit::AnyElement {
    let Some(list) = node.data::<DefList>() else {
        return div().into_any_element();
    };
    let ink = cx.theme().foreground;
    let mut column = div().w_full().min_w(px(0.)).flex().flex_col().gap_2();
    for (index, (term, body)) in list.items.iter().enumerate() {
        let term = term.clone();
        let body = body.clone();
        column = column.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(ink).child(term))
                .when(!body.trim().is_empty(), |item| {
                    item.child(
                        div().pl_4().child(
                            view(
                                SharedString::from(format!("md-def-{index}-{}", text_key(&body))),
                                body,
                                images.as_ref().clone(),
                                false,
                                cx,
                            )
                            .selectable(false),
                        ),
                    )
                }),
        );
    }
    column.into_any_element()
}

pub(super) fn render_figure(
    node: &MarkdownNode,
    images: &Arc<Option<ImageRoots>>,
    cx: &mut App,
) -> gpui_kit::AnyElement {
    let Some(figure) = node.data::<Figure>() else {
        return div().into_any_element();
    };
    let alt = figure.alt.clone();
    let url = figure.url.clone();
    let source = figure_source(&url, images.as_ref());
    let muted = cx.theme().muted_foreground;
    let open_url = url.clone();
    let open_images = Arc::clone(images);
    div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap_1()
        .when_some(source, |block, source| {
            block.child(
                img(source)
                    .id(SharedString::from(format!("fig-{}", text_key(&url))))
                    .w_full()
                    .max_h(px(360.))
                    .object_fit(ObjectFit::Contain)
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(move |_: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        open_image(&open_url, open_images.as_ref(), cx);
                    }),
            )
        })
        .when(!alt.is_empty(), |block| {
            block.child(div().text_base().text_color(muted).child(alt))
        })
        .into_any_element()
}

pub(super) fn figure_source(url: &str, images: &Option<ImageRoots>) -> Option<ImageSource> {
    if let Some(image) = data_image(url) {
        return Some(ImageSource::Image(Arc::new(image)));
    }
    if runebook::is_external_url(url) {
        return Some(url.to_string().into());
    }
    let path = images.as_ref()?.local_path(url)?;
    Some(path.as_path().into())
}

pub(super) fn open_image(url: &str, images: &Option<ImageRoots>, cx: &mut App) {
    if runebook::is_external_url(url) {
        cx.open_url(url);
        return;
    }
    let Some(images) = images else {
        return;
    };
    let Ok(path) = images.vault.media_file(&images.note, url) else {
        return;
    };
    let _ = spawn_desktop_open(&path);
}

pub(crate) fn spawn_desktop_open(path: &std::path::Path) -> std::io::Result<std::process::Child> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
}

pub(super) fn decode_base64(text: &str) -> Option<Vec<u8>> {
    fn value(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let (Some(a), Some(b)) = (value(chunk[0]), value(chunk[1])) else {
            return None;
        };
        let pad = chunk.iter().filter(|byte| **byte == b'=').count();
        if pad > 2 {
            return None;
        }
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = value(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = value(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

pub(super) fn percent_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = from_hex(bytes[index + 1])?;
            let low = from_hex(bytes[index + 2])?;
            out.push((high << 4) | low);
            index += 3;
        } else if bytes[index] == b'+' {
            out.push(b' ');
            index += 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    Some(out)
}

pub(super) fn from_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
