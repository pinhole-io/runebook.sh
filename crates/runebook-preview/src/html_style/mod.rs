//! Give HTML the same look as the markdown it stands in for.
//!
//! The kit styles a short list of tags. This pass rewrites the rest into
//! markdown the kit already draws, or into a private link the preview paints.
//! Fenced code, indented code, inline code, and comments stay literal.

use crate::fence::{closing_fence, leading_indent, opening_fence};

mod attr;
mod code;
mod replace_tag;

use attr::attr_value;
use code::{
    anchor_link, code_ranges, code_span, hr_line, indented_code, pre_end, pre_fence, pre_opens,
    rename_tags,
};
use replace_tag::{
    decode_entities, next_tag, outer_tag, pieces, replace_images, replace_inline_rules,
    replace_pairs, replace_quotes, widget_link,
};

pub const HTML_WIDGET: &str = "#rb-html-";

/// Rewrite HTML in `source` into markdown, outside code and comments.
pub fn style_html(source: &str) -> String {
    if source.is_empty() || indented_code(source) {
        return source.to_string();
    }
    lift_inline(&lift_blocks(source))
}

/// Text with tags removed and entities decoded.
pub fn visible_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut chars = html.chars();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            for next in chars.by_ref() {
                if next == '>' {
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    let decoded = decode_entities(&out);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `Some` when `html` is one `<dl>` of terms and definitions.
pub fn def_list(html: &str) -> Option<Vec<(String, String)>> {
    if !outer_tag(html, "dl") {
        return None;
    }
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<dl")?;
    let tag_end = open + html[open..].find('>')?;
    let close = lower.rfind("</dl>")?;
    if close < tag_end {
        return None;
    }
    let inner = &html[tag_end + 1..close];
    let mut items = Vec::new();
    let mut term: Option<String> = None;
    let mut body = String::new();
    let mut mode = DefMode::Skip;
    let mut buf = String::new();
    let mut index = 0;
    while let Some(tag) = next_tag(inner, index) {
        buf.push_str(&inner[index..tag.start]);
        let name = tag.name.as_str();
        if name == "dt" || name == "dd" {
            finish_def(&mut mode, &mut buf, &mut term, &mut body, &mut items);
            mode = if tag.close {
                DefMode::Skip
            } else if name == "dt" {
                DefMode::Term
            } else {
                DefMode::Body
            };
            buf.clear();
        } else {
            buf.push_str(&inner[tag.start..tag.end]);
        }
        index = tag.end;
    }
    buf.push_str(&inner[index..]);
    finish_def(&mut mode, &mut buf, &mut term, &mut body, &mut items);
    flush_def(&mut term, &mut body, &mut items);
    if items.is_empty() { None } else { Some(items) }
}

/// `Some(url, caption)` when `html` is one `<figure>` with an image.
pub fn figure_html(html: &str) -> Option<(String, String)> {
    if !outer_tag(html, "figure") || html.to_ascii_lowercase().contains("<details") {
        return None;
    }
    let img = first_tag(html, "img")?;
    let src = attr_value(&img, "src")?;
    if src.is_empty() {
        return None;
    }
    let alt = attr_value(&img, "alt").unwrap_or_default();
    let caption = figcaption(html);
    let caption = if caption.is_empty() { alt } else { caption };
    Some((src, caption))
}

enum DefMode {
    Skip,
    Term,
    Body,
}

fn finish_def(
    mode: &mut DefMode,
    buf: &mut String,
    term: &mut Option<String>,
    body: &mut String,
    items: &mut Vec<(String, String)>,
) {
    match mode {
        DefMode::Term => {
            flush_def(term, body, items);
            let text = visible_text(buf);
            *term = Some(if text.is_empty() {
                "Term".to_string()
            } else {
                text
            });
        }
        DefMode::Body => {
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(buf.trim());
        }
        DefMode::Skip => {}
    }
    buf.clear();
    *mode = DefMode::Skip;
}

fn flush_def(term: &mut Option<String>, body: &mut String, items: &mut Vec<(String, String)>) {
    let Some(term_text) = term.take() else {
        return;
    };
    items.push((term_text, body.trim().to_string()));
    body.clear();
}

fn figcaption(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let Some(start) = lower.find("<figcaption") else {
        return String::new();
    };
    let Some(rel) = html[start..].find('>') else {
        return String::new();
    };
    let content = start + rel + 1;
    let Some(close) = lower[content..].find("</figcaption>") else {
        return String::new();
    };
    visible_text(&html[content..content + close])
}

fn first_tag(html: &str, name: &str) -> Option<String> {
    let mut index = 0;
    while let Some(tag) = next_tag(html, index) {
        if !tag.close && tag.name == name {
            return Some(html[tag.start..tag.end].to_string());
        }
        index = tag.end;
    }
    None
}

fn lift_blocks(source: &str) -> String {
    let lines = pieces(source);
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
        if pre_opens(body)
            && let Some(end) = pre_end(&lines, index)
        {
            let mut block = String::new();
            for line in &lines[index..=end] {
                block.push_str(line.raw);
            }
            if let Some(fenced) = pre_fence(&block) {
                out.push_str(&fenced);
                index = end + 1;
                continue;
            }
        }
        if hr_line(body) {
            out.push_str("---");
            if lines[index].raw.ends_with('\n') {
                out.push('\n');
            }
            index += 1;
            continue;
        }
        out.push_str(lines[index].raw);
        index += 1;
    }
    out
}

fn lift_inline(source: &str) -> String {
    let source = map_gaps(source, rename_tags);
    let source = map_gaps(&source, replace_quotes);
    let source = map_gaps(&source, replace_images);
    let source = map_gaps(&source, replace_inline_rules);
    let source = map_gaps(&source, |gap| {
        replace_pairs(gap, &["kbd", "sup", "sub", "small"], widget_link)
    });
    let source = map_gaps(&source, |gap| {
        replace_pairs(gap, &["code", "samp"], code_span)
    });
    map_gaps(&source, |gap| replace_pairs(gap, &["a"], anchor_link))
}

fn map_gaps(source: &str, mut edit: impl FnMut(&str) -> String) -> String {
    let protected = protected_ranges(source);
    let mut out = String::with_capacity(source.len());
    let mut cursor = 0;
    for (start, end) in protected {
        if cursor < start {
            out.push_str(&edit(&source[cursor..start]));
        }
        out.push_str(&source[start..end]);
        cursor = end;
    }
    if cursor < source.len() {
        out.push_str(&edit(&source[cursor..]));
    }
    out
}

fn protected_ranges(source: &str) -> Vec<(usize, usize)> {
    let mut ranges = fence_ranges(source);
    ranges.extend(comment_ranges(source, &ranges));
    ranges.extend(code_ranges(source, &ranges));
    ranges.sort_by_key(|range| range.0);
    ranges
}

fn covered(ranges: &[(usize, usize)], index: usize) -> bool {
    let pos = ranges.partition_point(|range| range.0 <= index);
    pos > 0 && index < ranges[pos - 1].1
}

fn fence_ranges(source: &str) -> Vec<(usize, usize)> {
    let lines = pieces(source);
    let mut ranges = Vec::new();
    let mut index = 0;
    let mut fence: Option<(char, usize, usize)> = None;
    while index < lines.len() {
        let body = lines[index].body;
        if let Some((marker, count, start)) = fence {
            if closing_fence(body, marker, count) {
                ranges.push((start, lines[index].end));
                fence = None;
            }
            index += 1;
            continue;
        }
        if let Some((marker, count)) = opening_fence(body) {
            fence = Some((marker, count, lines[index].start));
        }
        index += 1;
    }
    if let Some((_, _, start)) = fence {
        ranges.push((start, source.len()));
    }
    ranges
}

fn comment_ranges(source: &str, fences: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut ranges = Vec::new();
    let mut index = 0;
    while index + 4 <= bytes.len() {
        if covered(fences, index) {
            index += 1;
            continue;
        }
        if &bytes[index..index + 4] == b"<!--" {
            let start = index;
            index += 4;
            let mut end = None;
            while index + 3 <= bytes.len() {
                if &bytes[index..index + 3] == b"-->" {
                    end = Some(index + 3);
                    break;
                }
                index += 1;
            }
            let end = end.unwrap_or(source.len());
            ranges.push((start, end));
            index = end;
            continue;
        }
        index += 1;
    }
    ranges
}

#[cfg(test)]
mod tests;
