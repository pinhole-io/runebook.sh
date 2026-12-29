use super::render_decode::{decode_base64, percent_decode};
use super::*;

pub(super) fn backtick_run(text: &str) -> usize {
    let mut run = 0;
    let mut longest = 0;
    for ch in text.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    longest
}

pub(super) fn strip_footnote(raw: &str) -> String {
    let mut lines = raw.lines();
    let Some(first) = lines.next() else {
        return String::new();
    };
    let mut body = first
        .split_once("]:")
        .map(|(_, rest)| rest.trim_start().to_string())
        .unwrap_or_default();
    for line in lines {
        body.push('\n');
        if let Some(rest) = line.strip_prefix("    ") {
            body.push_str(rest);
        } else if let Some(rest) = line.strip_prefix('\t') {
            body.push_str(rest);
        } else {
            body.push_str(line);
        }
    }
    body
}

impl MarkdownPlugin for HtmlInline {
    fn name(&self) -> &str {
        "html-inline"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Link(link) = node else {
            return None;
        };
        let kind = link.url.strip_prefix(runebook_preview::HTML_WIDGET)?;
        if !matches!(kind, "kbd" | "sup" | "sub" | "small") {
            return None;
        }
        let label = plain_text(node);
        if label.is_empty() {
            return None;
        }
        Some(MarkdownNode::new("html-inline", kind.to_string()).text(label))
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let kind = node.data::<String>()?;
        let text = node.as_text().to_string();
        let size = context.font_size();
        let element = match kind.as_str() {
            "kbd" => {
                let box_size = size * 0.85;
                div()
                    .px_1()
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(px(3.))
                    .bg(cx.theme().secondary)
                    .text_size(box_size)
                    .line_height(box_size)
                    .child(text)
                    .into_any_element()
            }
            "sup" => {
                let box_size = size * 0.65;
                div()
                    .text_size(box_size)
                    .line_height(box_size)
                    .child(text)
                    .into_any_element()
            }
            "sub" => {
                let box_size = size * 0.65;
                div()
                    .text_size(box_size)
                    .line_height(box_size)
                    .child(text)
                    .into_any_element()
            }
            _ => {
                let box_size = size * 0.85;
                div()
                    .text_size(box_size)
                    .line_height(box_size)
                    .text_color(cx.theme().muted_foreground)
                    .child(text)
                    .into_any_element()
            }
        };
        let baseline = match kind.as_str() {
            "sup" => size,
            "sub" => size * 0.15,
            "small" => size * 0.75,
            _ => size * 0.8,
        };
        Some(InlineElement::new(element).with_baseline(baseline))
    }
}

pub(super) fn plain_text(node: &markdown_ast::Node) -> String {
    match node {
        markdown_ast::Node::Text(text) => text.value.clone(),
        markdown_ast::Node::InlineCode(code) => code.value.clone(),
        other => other
            .children()
            .map(|children| children.iter().map(plain_text).collect())
            .unwrap_or_default(),
    }
}

pub(super) fn data_image(url: &str) -> Option<Image> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let mime = meta.split(';').next()?.trim();
    let format = ImageFormat::from_mime_type(mime)?;
    let bytes = if meta.split(';').any(|part| part.trim() == "base64") {
        decode_base64(data)?
    } else {
        percent_decode(data)?
    };
    if bytes.is_empty() || bytes.len() > MAX_IMAGE as usize {
        return None;
    }
    Some(Image::from_bytes(format, bytes))
}
