//! Markdown rows in a note.
//!
//! A row is one Markdown block. That is a heading, a paragraph, a list item,
//! a quote, a table, a code block, an HTML block, a footnote, or a link
//! definition. A blank line separates rows. A block that owns a blank line
//! keeps that line.

use crate::fence::{closing_fence, leading_indent, opening_fence};

mod constants;
mod end;

use end::{
    footnote_end, html_block_end, html_block_start, html_interrupts, is_footnote_def, is_link_def,
    link_def_end, math_end,
};

/// Byte range of one row in the note source. `end` includes the row's last newline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceRow {
    pub start: usize,
    pub end: usize,
}

/// Split `source` into selectable rows.
pub fn split_rows(source: &str) -> Vec<SourceRow> {
    let lines = source_lines(source);
    let mut rows = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if lines[index].body.trim().is_empty() {
            index += 1;
            continue;
        }
        let end = row_end(&lines, index);
        rows.push(SourceRow {
            start: lines[index].start,
            end: lines[end].end,
        });
        index = end + 1;
    }
    rows
}

struct Line<'a> {
    start: usize,
    end: usize,
    body: &'a str,
}

fn source_lines(source: &str) -> Vec<Line<'_>> {
    let mut start = 0;
    let mut lines = Vec::new();
    if source.is_empty() {
        return lines;
    }
    for piece in source.split_inclusive('\n') {
        let end = start + piece.len();
        let body = piece.strip_suffix('\n').unwrap_or(piece);
        let body = body.strip_suffix('\r').unwrap_or(body);
        lines.push(Line { start, end, body });
        start = end;
    }
    lines
}

fn row_end(lines: &[Line<'_>], start: usize) -> usize {
    let body = lines[start].body;
    if let Some((marker, count)) = opening_fence(body) {
        return close_fence(lines, start, marker, count);
    }
    if let Some(kind) = html_block_start(body) {
        return html_block_end(lines, start, kind);
    }
    if is_math_open(body) {
        return math_end(lines, start);
    }
    if is_footnote_def(body) {
        return footnote_end(lines, start);
    }
    if is_link_def(body) {
        return link_def_end(lines, start);
    }
    if is_table(body) {
        return run_while(lines, start, is_table);
    }
    if is_heading(body) || is_hr(body) {
        return start;
    }
    if is_quote(body) {
        return quote_end(lines, start);
    }
    if let Some(indent) = list_indent(body) {
        return list_end(lines, start, indent);
    }
    if indented_code_start(body) {
        return indented_code_end(lines, start);
    }
    paragraph_end(lines, start)
}

/// A heading that follows body text or a table needs room above it.
///
/// The preview draws each block as its own row, so the gap lives on the row.
/// The first row stays flush. A heading that follows a heading stays tight.
pub fn heading_needs_room(previous: Option<&str>, row: &str) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    row_is_heading(row) && !row_is_heading(previous)
}

fn row_is_heading(row: &str) -> bool {
    row.lines()
        .next()
        .is_some_and(|line| is_heading(line.trim_end_matches('\r')))
}

/// Left padding, in pixels, for a nested list item.
pub fn list_pad(row: &str) -> f32 {
    let Some(line) = row.lines().next() else {
        return 0.;
    };
    match list_indent(line) {
        Some(indent) if indent > 0 => indent as f32 * 8.,
        _ => 0.,
    }
}

fn close_fence(lines: &[Line<'_>], start: usize, marker: char, count: usize) -> usize {
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if closing_fence(line.body, marker, count) {
            return index;
        }
    }
    lines.len() - 1
}

fn run_while(lines: &[Line<'_>], start: usize, keep: fn(&str) -> bool) -> usize {
    let mut end = start;
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if line.body.trim().is_empty() || !keep(line.body) {
            break;
        }
        end = index;
    }
    end
}

fn list_end(lines: &[Line<'_>], start: usize, marker_indent: usize) -> usize {
    let mut end = start;
    let mut index = start + 1;
    while index < lines.len() {
        let body = lines[index].body;
        if body.trim().is_empty() {
            let Some(next) = next_content(lines, index) else {
                break;
            };
            let next_body = lines[next].body;
            if list_indent(next_body).is_some_and(|indent| indent <= marker_indent) {
                break;
            }
            if leading_indent(next_body) <= marker_indent {
                break;
            }
            end = next;
            index = next + 1;
            continue;
        }
        if starts_block(body) || leading_indent(body) <= marker_indent {
            break;
        }
        end = index;
        index += 1;
    }
    end
}

fn paragraph_end(lines: &[Line<'_>], start: usize) -> usize {
    let mut end = start;
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if line.body.trim().is_empty() {
            break;
        }
        if is_setext_underline(line.body) {
            return index;
        }
        if starts_block(line.body) {
            break;
        }
        end = index;
    }
    end
}

fn quote_end(lines: &[Line<'_>], start: usize) -> usize {
    let mut end = start;
    let mut index = start + 1;
    while index < lines.len() {
        if lines[index].body.trim().is_empty() {
            let Some(next) = next_content(lines, index) else {
                break;
            };
            if !is_quote(lines[next].body) {
                break;
            }
            end = next;
            index = next + 1;
            continue;
        }
        if !is_quote(lines[index].body) {
            break;
        }
        end = index;
        index += 1;
    }
    end
}

fn next_content(lines: &[Line<'_>], blank: usize) -> Option<usize> {
    (blank + 1..lines.len()).find(|index| !lines[*index].body.trim().is_empty())
}

fn starts_block(body: &str) -> bool {
    opening_fence(body).is_some()
        || is_table(body)
        || is_heading(body)
        || is_hr(body)
        || is_quote(body)
        || list_indent(body).is_some()
        || html_interrupts(body)
        || is_footnote_def(body)
        || is_link_def(body)
        || is_math_open(body)
}

fn is_heading(line: &str) -> bool {
    let indent = leading_indent(line);
    if indent > 3 {
        return false;
    }
    let rest = &line[indent..];
    let hashes = rest.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&hashes) {
        return false;
    }
    match rest.as_bytes().get(hashes) {
        None | Some(b' ' | b'\t') => true,
        Some(_) => false,
    }
}

fn is_hr(line: &str) -> bool {
    let indent = leading_indent(line);
    if indent > 3 {
        return false;
    }
    let rest = line[indent..].trim();
    if rest.len() < 3 {
        return false;
    }
    let Some(marker) = rest.chars().next() else {
        return false;
    };
    if marker != '-' && marker != '*' && marker != '_' {
        return false;
    }
    let marks = rest.chars().filter(|ch| *ch == marker).count();
    marks >= 3
        && rest
            .chars()
            .all(|ch| ch == marker || ch == ' ' || ch == '\t')
}

fn is_quote(line: &str) -> bool {
    let indent = leading_indent(line);
    indent <= 3 && line[indent..].starts_with('>')
}

fn is_table(line: &str) -> bool {
    let rest = line.trim_start();
    rest.starts_with('|') && rest.matches('|').count() >= 2
}

fn list_indent(line: &str) -> Option<usize> {
    let indent = leading_indent(line);
    let rest = &line[indent..];
    let bytes = rest.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if matches!(bytes[0], b'-' | b'+' | b'*') {
        return matches!(bytes.get(1), Some(b' ' | b'\t')).then_some(indent);
    }
    let digits = rest.chars().take_while(|ch| ch.is_ascii_digit()).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let marker = *rest.as_bytes().get(digits)?;
    if marker != b'.' && marker != b')' {
        return None;
    }
    matches!(rest.as_bytes().get(digits + 1), Some(b' ' | b'\t')).then_some(indent)
}

fn is_setext_underline(line: &str) -> bool {
    let indent = leading_indent(line);
    if indent > 3 {
        return false;
    }
    let rest = line[indent..].trim_end();
    let Some(marker) = rest.chars().next() else {
        return false;
    };
    (marker == '=' || marker == '-') && rest.chars().all(|ch| ch == marker)
}

fn indented_code_start(line: &str) -> bool {
    leading_indent(line) >= 4 && !line.trim().is_empty() && list_indent(line).is_none()
}

fn indented_code_end(lines: &[Line<'_>], start: usize) -> usize {
    let mut end = start;
    let mut index = start + 1;
    while index < lines.len() {
        if lines[index].body.trim().is_empty() {
            let Some(next) = next_content(lines, index) else {
                break;
            };
            if !indented_code_start(lines[next].body) {
                break;
            }
            end = next;
            index = next + 1;
            continue;
        }
        if !indented_code_start(lines[index].body) {
            break;
        }
        end = index;
        index += 1;
    }
    end
}

fn is_math_open(line: &str) -> bool {
    let indent = leading_indent(line);
    indent <= 3 && line[indent..].trim() == "$$"
}

enum HtmlKind {
    UntilClose(&'static str),
    Comment,
    Instruction,
    Declaration,
    Cdata,
    Container(String),
    UntilBlank { interrupt: bool },
}

#[cfg(test)]
mod tests;
