use super::inline::backtick_run;
use super::types::{DetailState, SourcePiece};
use super::*;

pub(super) fn render_details(
    node: &MarkdownNode,
    images: &Arc<Option<ImageRoots>>,
    cx: &mut App,
) -> gpui_kit::AnyElement {
    let Some(details) = node.data::<Details>() else {
        return div().into_any_element();
    };
    let key = text_key(&format!("{}\n{}", details.summary, details.body));
    let starts_open = details.starts_open;
    let open = {
        let state = details_state()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if state.shut.contains(&key) {
            false
        } else {
            starts_open || state.open.contains(&key)
        }
    };
    let summary = details.summary.clone();
    let body = details.body.clone();
    let marker = if open { "▾" } else { "▸" };
    let border = cx.theme().border;
    let fill = cx.theme().secondary;
    let ink = cx.theme().foreground;
    div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .id(SharedString::from(format!("md-summary-{key}")))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(fill)
                .cursor_pointer()
                .text_color(ink)
                .child(marker.to_string())
                .child(summary)
                .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _, cx| {
                    cx.stop_propagation();
                    let mut state = details_state()
                        .lock()
                        .unwrap_or_else(|err| err.into_inner());
                    if state.open.len() + state.shut.len() >= 128 {
                        state.open.clear();
                        state.shut.clear();
                    }
                    let shown = if state.shut.contains(&key) {
                        false
                    } else {
                        starts_open || state.open.contains(&key)
                    };
                    if shown {
                        state.open.remove(&key);
                        state.shut.insert(key);
                    } else {
                        state.shut.remove(&key);
                        state.open.insert(key);
                    }
                    cx.refresh_windows();
                }),
        )
        .when(open && !body.trim().is_empty(), |block| {
            block.child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().w(px(2.)).bg(border))
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            view(
                                SharedString::from(format!("md-details-{key}")),
                                body,
                                images.as_ref().clone(),
                                false,
                                cx,
                            )
                            .selectable(false),
                        ),
                    ),
            )
        })
        .into_any_element()
}

pub(super) fn details_state() -> &'static Mutex<DetailState> {
    static STATE: OnceLock<Mutex<DetailState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(DetailState {
            open: HashSet::new(),
            shut: HashSet::new(),
        })
    })
}

pub(super) fn text_key(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

pub(super) const DETAILS_FENCE: &str = "runebook-details";

/// CommonMark ends a `<details>` block at a blank line.
/// One fence keeps the element together so the summary can hide the body.
pub(super) fn shield_details(source: &str) -> String {
    let lines = source_pieces(source);
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    let mut fence: Option<(char, usize)> = None;
    while index < lines.len() {
        let body = lines[index].body;
        if let Some((marker, count)) = fence {
            if closing_fence(body, marker, count) {
                fence = None;
            }
            out.push_str(lines[index].raw);
            index += 1;
            continue;
        }
        if let Some(open) = opening_fence(body) {
            fence = Some(open);
            out.push_str(lines[index].raw);
            index += 1;
            continue;
        }
        if details_opens(body)
            && let Some(end) = details_span(&lines, index)
        {
            let mut html = String::new();
            for line in &lines[index..=end] {
                html.push_str(line.raw);
            }
            out.push_str(&details_fence(&html));
            index = end + 1;
            continue;
        }
        out.push_str(lines[index].raw);
        index += 1;
    }
    out
}

pub(super) fn source_pieces(source: &str) -> Vec<SourcePiece<'_>> {
    let mut start = 0;
    let mut pieces = Vec::new();
    for raw in source.split_inclusive('\n') {
        let end = start + raw.len();
        let body = raw.trim_end_matches(['\n', '\r']);
        pieces.push(SourcePiece {
            body,
            raw: &source[start..end],
        });
        start = end;
    }
    pieces
}

pub(super) fn details_span(lines: &[SourcePiece<'_>], start: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut fence: Option<(char, usize)> = None;
    let mut closed = false;
    for (index, line) in lines.iter().enumerate().skip(start) {
        if let Some((marker, count)) = fence {
            if closing_fence(line.body, marker, count) {
                fence = None;
            }
            continue;
        }
        if index != start
            && let Some(open) = opening_fence(line.body)
        {
            fence = Some(open);
            continue;
        }
        if has_details_close(line.body) {
            closed = true;
        }
        depth += details_delta(line.body);
        if closed && depth <= 0 {
            return Some(index);
        }
    }
    None
}

pub(super) fn details_fence(html: &str) -> String {
    let fence = "`".repeat(backtick_run(html).max(2) + 1);
    let mut out = String::with_capacity(html.len() + fence.len() * 2 + DETAILS_FENCE.len() + 3);
    out.push_str(&fence);
    out.push_str(DETAILS_FENCE);
    out.push('\n');
    out.push_str(html);
    if !html.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&fence);
    out.push('\n');
    out
}

pub(super) fn details_opens(line: &str) -> bool {
    let indent = leading_indent(line);
    if indent > 3 {
        return false;
    }
    let Some(rest) = line.get(indent..) else {
        return false;
    };
    let tag = "<details";
    let Some(head) = rest.get(..tag.len()) else {
        return false;
    };
    if !head.eq_ignore_ascii_case(tag) {
        return false;
    }
    let boundary = rest.as_bytes().get(tag.len()).copied().unwrap_or(b' ');
    !boundary.is_ascii_alphanumeric()
}

pub(super) fn has_details_close(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let mut start = 0;
    while let Some(at) = lower[start..].find("</details") {
        let index = start + at;
        let after = index + "</details".len();
        let boundary = lower.as_bytes().get(after).copied().unwrap_or(b' ');
        if !boundary.is_ascii_alphanumeric() {
            return true;
        }
        start = index + 1;
    }
    false
}

pub(super) fn details_delta(line: &str) -> i32 {
    let lower = line.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let tag = "details";
    let mut delta = 0i32;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let close = bytes.get(index + 1) == Some(&b'/');
        let name_at = if close { index + 2 } else { index + 1 };
        if lower.len() >= name_at + tag.len() && lower[name_at..].starts_with(tag) {
            let after = name_at + tag.len();
            let boundary = bytes.get(after).copied().unwrap_or(b' ');
            if !boundary.is_ascii_alphanumeric() {
                if close {
                    delta -= 1;
                } else if !void_tag(&lower[after..]) {
                    delta += 1;
                }
            }
        }
        index += 1;
    }
    delta
}

pub(super) fn void_tag(after_name: &str) -> bool {
    after_name
        .find('>')
        .is_some_and(|end| after_name[..end].trim_end().ends_with('/'))
}

pub(super) fn details_parts(html: &str) -> Option<Details> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<details")?;
    let end = lower.rfind("</details>")?;
    if end < open {
        return None;
    }
    let (summary, body_at) = if let Some(start) = lower.find("<summary") {
        let content = start + lower[start..].find('>')? + 1;
        let close = content + lower[content..].find("</summary>")?;
        let summary = runebook_preview::visible_text(&html[content..close]);
        let summary = if summary.is_empty() {
            "Details".to_string()
        } else {
            summary
        };
        (summary, close + "</summary>".len())
    } else {
        let after = open + lower[open..].find('>')? + 1;
        ("Details".to_string(), after)
    };
    if body_at > end {
        return None;
    }
    let open_tag_end = open + lower[open..].find('>')? + 1;
    let starts_open = html[open..open_tag_end].split_whitespace().any(|part| {
        part.trim_matches(|ch: char| matches!(ch, '<' | '>' | '/'))
            .split('=')
            .next()
            .unwrap_or("")
            .eq_ignore_ascii_case("open")
    });
    Some(Details {
        summary,
        body: html[body_at..end].trim().to_string(),
        starts_open,
    })
}
