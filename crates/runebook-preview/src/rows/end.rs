use super::constants::{BLOCK_TAGS, SPAN_TAGS};
use super::*;

pub(super) fn math_end(lines: &[Line<'_>], start: usize) -> usize {
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if is_math_open(line.body) {
            return index;
        }
    }
    lines.len() - 1
}

pub(super) fn is_footnote_def(line: &str) -> bool {
    footnote_label(line).is_some()
}

pub(super) fn footnote_label(line: &str) -> Option<&str> {
    let indent = leading_indent(line);
    if indent > 3 {
        return None;
    }
    let rest = line[indent..].strip_prefix("[^")?;
    let (label, _) = rest.split_once("]:")?;
    if label.is_empty() || label.contains(['[', ']', '^', ' ']) {
        return None;
    }
    Some(label)
}

pub(super) fn footnote_end(lines: &[Line<'_>], start: usize) -> usize {
    let mut end = start;
    let mut index = start + 1;
    while index < lines.len() {
        let body = lines[index].body;
        if body.trim().is_empty() {
            let Some(next) = next_content(lines, index) else {
                break;
            };
            if leading_indent(lines[next].body) < 4 || starts_block(lines[next].body) {
                break;
            }
            end = next;
            index = next + 1;
            continue;
        }
        if leading_indent(body) < 4 || starts_block(body) {
            break;
        }
        end = index;
        index += 1;
    }
    end
}

pub(super) fn is_link_def(line: &str) -> bool {
    link_label(line).is_some()
}

pub(super) fn link_label(line: &str) -> Option<&str> {
    let indent = leading_indent(line);
    if indent > 3 {
        return None;
    }
    let rest = line[indent..].strip_prefix('[')?;
    if rest.starts_with('^') {
        return None;
    }
    let (label, _) = rest.split_once("]:")?;
    if label.is_empty() || label.contains(['[', ']']) {
        return None;
    }
    Some(label)
}

pub(super) fn link_def_end(lines: &[Line<'_>], start: usize) -> usize {
    let Some(line) = lines.get(start + 1) else {
        return start;
    };
    if line.body.trim().is_empty() || starts_block(line.body) {
        return start;
    }
    let trimmed = line.body.trim();
    if trimmed.starts_with(['"', '\'', '(']) || leading_indent(line.body) >= 1 {
        return start + 1;
    }
    start
}

pub(super) fn html_interrupts(line: &str) -> bool {
    html_block_start(line).is_some_and(HtmlKind::interrupts)
}

pub(super) fn html_block_end(lines: &[Line<'_>], start: usize, kind: HtmlKind) -> usize {
    match kind {
        HtmlKind::UntilClose(tag) => until_close(lines, start, tag),
        HtmlKind::Comment => until_token(lines, start, "-->"),
        HtmlKind::Instruction => until_token(lines, start, "?>"),
        HtmlKind::Declaration => until_token(lines, start, ">"),
        HtmlKind::Cdata => until_token(lines, start, "]]>"),
        HtmlKind::Container(tag) => container_end(lines, start, &tag),
        HtmlKind::UntilBlank { .. } => until_blank(lines, start),
    }
}

pub(super) fn until_blank(lines: &[Line<'_>], start: usize) -> usize {
    let mut end = start;
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if line.body.trim().is_empty() {
            break;
        }
        end = index;
    }
    end
}

pub(super) fn until_token(lines: &[Line<'_>], start: usize, token: &str) -> usize {
    for (index, line) in lines.iter().enumerate().skip(start) {
        if line.body.contains(token) {
            return index;
        }
    }
    lines.len() - 1
}

pub(super) fn until_close(lines: &[Line<'_>], start: usize, tag: &str) -> usize {
    let needle = format!("</{tag}");
    for (index, line) in lines.iter().enumerate().skip(start) {
        if !line.body.to_ascii_lowercase().contains(&needle) {
            continue;
        }
        if index == start && open_delta(line.body, tag) > 0 {
            continue;
        }
        return index;
    }
    lines.len() - 1
}

pub(super) fn container_end(lines: &[Line<'_>], start: usize, tag: &str) -> usize {
    let mut depth = 0i32;
    for (index, line) in lines.iter().enumerate().skip(start) {
        depth += open_delta(line.body, tag);
        if depth <= 0 {
            return index;
        }
    }
    lines.len() - 1
}

pub(super) fn open_delta(line: &str, tag: &str) -> i32 {
    let lower = line.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut delta = 0i32;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let close = bytes.get(index + 1) == Some(&b'/');
        let name_at = if close { index + 2 } else { index + 1 };
        if lower[name_at..].starts_with(tag) {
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

impl HtmlKind {
    pub(super) fn interrupts(self) -> bool {
        match self {
            Self::UntilBlank { interrupt } => interrupt,
            _ => true,
        }
    }
}

pub(super) fn html_block_start(line: &str) -> Option<HtmlKind> {
    let indent = leading_indent(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    if rest.starts_with("<!--") {
        return Some(HtmlKind::Comment);
    }
    if rest.starts_with("<?") {
        return Some(HtmlKind::Instruction);
    }
    if rest.starts_with("<![CDATA[") {
        return Some(HtmlKind::Cdata);
    }
    if rest.starts_with("<!") {
        return Some(HtmlKind::Declaration);
    }
    let (close, name) = tag_name(rest)?;
    if matches!(name.as_str(), "script" | "pre" | "style" | "textarea") && !close {
        return Some(HtmlKind::UntilClose(match name.as_str() {
            "script" => "script",
            "pre" => "pre",
            "style" => "style",
            _ => "textarea",
        }));
    }
    if BLOCK_TAGS.contains(&name.as_str()) && !close {
        if SPAN_TAGS.contains(&name.as_str()) {
            return Some(HtmlKind::Container(name));
        }
        return Some(HtmlKind::UntilBlank { interrupt: true });
    }
    if rest.contains('>') {
        return Some(HtmlKind::UntilBlank { interrupt: false });
    }
    None
}

pub(super) fn tag_name(rest: &str) -> Option<(bool, String)> {
    let inner = rest.strip_prefix('<')?;
    let close = inner.starts_with('/');
    let inner = inner.strip_prefix('/').unwrap_or(inner);
    if !inner.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
        return None;
    }
    let name_len = inner
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric())
        .count();
    let name = inner[..name_len].to_ascii_lowercase();
    let after = inner[name_len..].chars().next().unwrap_or(' ');
    if !(after.is_ascii_whitespace() || after == '>' || after == '/') {
        return None;
    }
    Some((close, name))
}
