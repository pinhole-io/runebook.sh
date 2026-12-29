use super::replace_tag::{longest_run, starts_tag};
use super::*;

pub(super) fn code_ranges(source: &str, earlier: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut ranges = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if covered(earlier, index) || covered(&ranges, index) {
            index += 1;
            continue;
        }
        if bytes[index] != b'`' {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index] == b'`' {
            index += 1;
        }
        let count = index - start;
        let mut close = index;
        let mut found = None;
        while close < bytes.len() {
            if covered(earlier, close) {
                close += 1;
                continue;
            }
            if bytes[close] == b'`' {
                let run_start = close;
                while close < bytes.len() && bytes[close] == b'`' {
                    close += 1;
                }
                if close - run_start == count {
                    found = Some(close);
                    break;
                }
                continue;
            }
            close += 1;
        }
        if let Some(end) = found {
            ranges.push((start, end));
            index = end;
        }
    }
    ranges
}

pub(super) fn rename_tags(source: &str) -> String {
    const RENAMES: &[(&str, &str)] = &[
        ("cite", "em"),
        ("var", "em"),
        ("dfn", "em"),
        ("abbr", "u"),
        ("ins", "u"),
    ];
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while let Some(tag) = next_tag(source, index) {
        out.push_str(&source[index..tag.start]);
        let replacement = RENAMES
            .iter()
            .find(|(name, _)| *name == tag.name)
            .map(|(_, next)| *next);
        if let Some(next) = replacement {
            let name_at = tag.start + 1 + usize::from(tag.close);
            out.push_str(&source[tag.start..name_at]);
            out.push_str(next);
            let name_end = name_at + tag.name.len();
            out.push_str(&source[name_end..tag.end]);
        } else {
            out.push_str(&source[tag.start..tag.end]);
        }
        index = tag.end;
    }
    out.push_str(&source[index..]);
    out
}

pub(super) struct OpenTag {
    pub(super) name: String,
    pub(super) start: usize,
    pub(super) inner: usize,
}

pub(super) fn code_span(_open: &str, inner: &str) -> Option<String> {
    if inner.contains('\n') {
        return None;
    }
    Some(inline_code(&decode_entities(inner)))
}

pub(super) fn anchor_link(open: &str, inner: &str) -> Option<String> {
    let href = attr_value(open, "href")?;
    if href.is_empty() || inner.contains('[') || inner.contains(']') {
        return None;
    }
    let dest = markdown_dest(&href)?;
    let label = inner.trim();
    if label.is_empty() {
        return None;
    }
    Some(format!("[{label}]({dest})"))
}

pub(super) fn inline_code(text: &str) -> String {
    let ticks = "`".repeat(longest_run(text, '`') + 1);
    if text.starts_with('`') || text.ends_with('`') || text.starts_with(' ') || text.ends_with(' ')
    {
        format!("{ticks} {text} {ticks}")
    } else {
        format!("{ticks}{text}{ticks}")
    }
}

pub(super) fn escape_label(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(']', "\\]")
        .replace('\n', " ")
}

pub(super) fn markdown_dest(url: &str) -> Option<String> {
    if url
        .chars()
        .any(|ch| ch.is_whitespace() || ch == '<' || ch == '>')
    {
        return None;
    }
    if url.contains('(') || url.contains(')') {
        Some(format!("<{url}>"))
    } else {
        Some(url.to_string())
    }
}

pub(super) fn pre_fence(block: &str) -> Option<String> {
    let lower = block.to_ascii_lowercase();
    let open = lower.find("<pre")?;
    let tag_end = open + block[open..].find('>')?;
    let close = lower.rfind("</pre>")?;
    if close < tag_end {
        return None;
    }
    let open_tag = &block[open..=tag_end];
    let raw_inner = &block[tag_end + 1..close];
    let lang = code_lang(open_tag, raw_inner);
    let inner = strip_code_wrap(raw_inner);
    let mut text = decode_entities(inner);
    if text.starts_with('\n') {
        text.remove(0);
    }
    if text.ends_with('\n') {
        text.pop();
    }
    Some(fenced(lang.as_deref(), &text))
}

pub(super) fn strip_code_wrap(inner: &str) -> &str {
    let trimmed = inner.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("<code") {
        return inner;
    }
    let Some(rel) = trimmed.find('>') else {
        return inner;
    };
    let Some(close) = lower.rfind("</code>") else {
        return inner;
    };
    if close < rel {
        return inner;
    }
    let lead = inner.len() - inner.trim_start().len();
    &inner[lead + rel + 1..lead + close]
}

pub(super) fn code_lang(open_pre: &str, inner: &str) -> Option<String> {
    attr_value(open_pre, "class")
        .as_deref()
        .and_then(language_class)
        .or_else(|| {
            let trimmed = inner.trim_start();
            let lower = trimmed.to_ascii_lowercase();
            if !lower.starts_with("<code") {
                return None;
            }
            let end = trimmed.find('>')?;
            language_class(&attr_value(&trimmed[..=end], "class")?)
        })
}

pub(super) fn language_class(class: &str) -> Option<String> {
    class.split_whitespace().find_map(|part| {
        let lang = part
            .strip_prefix("language-")
            .or_else(|| part.strip_prefix("lang-"))?;
        let lang = lang.trim();
        if lang.is_empty() || lang.contains(['`', ' ', '\n']) {
            None
        } else {
            Some(lang.to_string())
        }
    })
}

pub(super) fn fenced(lang: Option<&str>, text: &str) -> String {
    let ticks = "`".repeat(longest_run(text, '`').max(2) + 1);
    let mut out = String::with_capacity(text.len() + ticks.len() * 2 + 8);
    out.push_str(&ticks);
    if let Some(lang) = lang {
        out.push_str(lang);
    }
    out.push('\n');
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&ticks);
    out.push('\n');
    out
}

pub(super) struct Tag {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) close: bool,
    pub(super) void: bool,
    pub(super) name: String,
}

pub(super) struct SourcePiece<'a> {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) body: &'a str,
    pub(super) raw: &'a str,
}

pub(super) fn indented_code(source: &str) -> bool {
    let mut any = false;
    for line in source.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let indent = leading_indent(line);
        if indent < 4 {
            return false;
        }
        any = true;
    }
    any
}

pub(super) fn pre_opens(line: &str) -> bool {
    let indent = leading_indent(line);
    if indent > 3 {
        return false;
    }
    let rest = &line[indent..];
    starts_tag(rest, "pre")
}

pub(super) fn pre_end(lines: &[SourcePiece<'_>], start: usize) -> Option<usize> {
    for (index, line) in lines.iter().enumerate().skip(start) {
        if has_close(line.body, "pre") && (index != start || close_after_open(line.body, "pre")) {
            return Some(index);
        }
    }
    None
}

pub(super) fn close_after_open(line: &str, name: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let open = format!("<{name}");
    let close = format!("</{name}");
    let Some(at) = lower.find(&open) else {
        return false;
    };
    lower[at + open.len()..].contains(&close)
}

pub(super) fn hr_line(line: &str) -> bool {
    let indent = leading_indent(line);
    if indent > 3 {
        return false;
    }
    let rest = line[indent..].trim();
    let Some(tag) = next_tag(rest, 0) else {
        return false;
    };
    tag.start == 0 && tag.end == rest.len() && tag.name == "hr" && !tag.close
}

pub(super) fn has_close(line: &str, name: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let needle = format!("</{name}");
    let mut start = 0;
    while let Some(at) = lower[start..].find(&needle) {
        let index = start + at;
        let after = index + needle.len();
        let boundary = lower.as_bytes().get(after).copied().unwrap_or(b' ');
        if !boundary.is_ascii_alphanumeric() {
            return true;
        }
        start = index + 1;
    }
    false
}
