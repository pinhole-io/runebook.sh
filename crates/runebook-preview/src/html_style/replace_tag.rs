use super::code::{OpenTag, SourcePiece, Tag, escape_label, markdown_dest};
use super::*;

pub(super) fn replace_quotes(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while let Some(tag) = next_tag(source, index) {
        out.push_str(&source[index..tag.start]);
        if tag.name == "q" {
            out.push(if tag.close { '”' } else { '“' });
        } else {
            out.push_str(&source[tag.start..tag.end]);
        }
        index = tag.end;
    }
    out.push_str(&source[index..]);
    out
}

pub(super) fn replace_images(source: &str) -> String {
    replace_void(source, "img", |tag| {
        let src = attr_value(tag, "src")?;
        if src.is_empty() {
            return None;
        }
        let alt = attr_value(tag, "alt").unwrap_or_default();
        let dest = markdown_dest(&src)?;
        Some(format!("![{}]({dest})", escape_label(&alt)))
    })
}

pub(super) fn replace_inline_rules(source: &str) -> String {
    replace_void(source, "hr", |_| Some("\n\n---\n\n".to_string()))
}

pub(super) fn replace_void(
    source: &str,
    name: &str,
    mut edit: impl FnMut(&str) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while let Some(tag) = next_tag(source, index) {
        out.push_str(&source[index..tag.start]);
        let raw = &source[tag.start..tag.end];
        if !tag.close
            && tag.name == name
            && let Some(next) = edit(raw)
        {
            out.push_str(&next);
        } else {
            out.push_str(raw);
        }
        index = tag.end;
    }
    out.push_str(&source[index..]);
    out
}

pub(super) fn replace_pairs(
    source: &str,
    names: &[&str],
    mut edit: impl FnMut(&str, &str) -> Option<String>,
) -> String {
    let mut source = source.to_string();
    let mut passes = 0;
    while passes < 4096 {
        let Some((start, end, next)) = take_pair(&source, names, &mut edit) else {
            break;
        };
        source.replace_range(start..end, &next);
        passes += 1;
    }
    source
}

pub(super) fn take_pair(
    source: &str,
    names: &[&str],
    edit: &mut impl FnMut(&str, &str) -> Option<String>,
) -> Option<(usize, usize, String)> {
    let mut stack: Vec<OpenTag> = Vec::new();
    let mut index = 0;
    while let Some(tag) = next_tag(source, index) {
        let tracked = names.iter().any(|name| *name == tag.name);
        if tracked && !tag.close && !tag.void {
            stack.push(OpenTag {
                name: tag.name,
                start: tag.start,
                inner: tag.end,
            });
        } else if tracked
            && tag.close
            && let Some(pos) = stack.iter().rposition(|open| open.name == tag.name)
        {
            let open = stack.remove(pos);
            stack.truncate(pos);
            let raw_open = &source[open.start..open.inner];
            let inner = &source[open.inner..tag.start];
            if let Some(next) = edit(raw_open, inner) {
                return Some((open.start, tag.end, next));
            }
        }
        index = tag.end;
    }
    None
}

pub(super) fn widget_link(open: &str, inner: &str) -> Option<String> {
    let name = tag_name_of(open)?;
    let label = visible_text(inner);
    if label.is_empty() {
        return None;
    }
    Some(format!("[{}]({HTML_WIDGET}{name})", escape_label(&label)))
}

pub(super) fn next_tag(source: &str, from: usize) -> Option<Tag> {
    let bytes = source.as_bytes();
    let mut index = from;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let start = index;
        let mut cursor = index + 1;
        if cursor < bytes.len() && bytes[cursor] == b'/' {
            cursor += 1;
        }
        if cursor >= bytes.len() || !bytes[cursor].is_ascii_alphabetic() {
            index += 1;
            continue;
        }
        let name_at = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_alphanumeric() {
            cursor += 1;
        }
        let name = source[name_at..cursor].to_ascii_lowercase();
        let close = bytes.get(start + 1) == Some(&b'/');
        let mut quoted = None;
        let mut void = false;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if let Some(quote) = quoted {
                if byte == quote {
                    quoted = None;
                }
                cursor += 1;
                continue;
            }
            if byte == b'"' || byte == b'\'' {
                quoted = Some(byte);
                cursor += 1;
                continue;
            }
            if byte == b'/' {
                void = true;
                cursor += 1;
                continue;
            }
            if byte == b'>' {
                cursor += 1;
                return Some(Tag {
                    start,
                    end: cursor,
                    close,
                    void: void && !close,
                    name,
                });
            }
            cursor += 1;
        }
        return None;
    }
    None
}

pub(super) fn tag_name_of(open: &str) -> Option<String> {
    next_tag(open, 0).map(|tag| tag.name)
}

pub(super) fn outer_tag(html: &str, name: &str) -> bool {
    let trimmed = html.trim_start();
    let Some(tag) = next_tag(trimmed, 0) else {
        return false;
    };
    tag.start == 0 && !tag.close && tag.name == name
}

pub(super) fn decode_entities(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'&'
            && let Some((ch, next)) = entity(text, index)
        {
            out.push(ch);
            index = next;
            continue;
        }
        let ch = text[index..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

pub(super) fn entity(text: &str, start: usize) -> Option<(char, usize)> {
    let rest = text.get(start..)?;
    let end = rest.find(';')?;
    if !(3..=12).contains(&end) {
        return None;
    }
    let body = &rest[1..end];
    let next = start + end + 1;
    if let Some(number) = body.strip_prefix('#') {
        let code = if let Some(hex) = number.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            number.parse().ok()?
        };
        return Some((char::from_u32(code)?, next));
    }
    let ch = match body.to_ascii_lowercase().as_str() {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => return None,
    };
    Some((ch, next))
}

pub(super) fn pieces(source: &str) -> Vec<SourcePiece<'_>> {
    let mut start = 0;
    let mut lines = Vec::new();
    for raw in source.split_inclusive('\n') {
        let end = start + raw.len();
        let body = raw.trim_end_matches(['\n', '\r']);
        lines.push(SourcePiece {
            start,
            end,
            body,
            raw: &source[start..end],
        });
        start = end;
    }
    lines
}

pub(super) fn starts_tag(text: &str, name: &str) -> bool {
    let tag = format!("<{name}");
    let Some(head) = text.get(..tag.len()) else {
        return false;
    };
    if !head.eq_ignore_ascii_case(&tag) {
        return false;
    }
    let boundary = text.as_bytes().get(tag.len()).copied().unwrap_or(b' ');
    !boundary.is_ascii_alphanumeric()
}

pub(super) fn longest_run(text: &str, needle: char) -> usize {
    let mut run = 0;
    let mut longest = 0;
    for ch in text.chars() {
        if ch == needle {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    longest
}
