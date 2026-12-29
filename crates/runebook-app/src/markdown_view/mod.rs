//! Markdown preview for a note row and for Archivist text.
//!
//! Block images, rules, footnotes, definitions, and `<details>` are drawn here.
//! A local image path must stay inside the vault. The resolver refuses a
//! symlink and a file larger than 8 MiB. A remote image uses `http` or
//! `https`, with the same size limit. A failure shows the alt text and
//! does not include a path.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
    TextView, TextViewStyle, markdown_ast,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Image, ImageFormat, ImageSource, MouseButton, MouseDownEvent, MouseUpEvent,
    ObjectFit, SharedString, Window, div, img, px, rems,
};
use runebook::{NoteId, Vault};
use runebook_preview::{closing_fence, leading_indent, opening_fence};

mod detail;
mod inline;
mod render_decode;
mod types;

use detail::{DETAILS_FENCE, details_parts, render_details, shield_details};
#[cfg(test)]
use inline::data_image;
use inline::{plain_text, strip_footnote};
pub(crate) use render_decode::spawn_desktop_open;
use render_decode::{render_deflist, render_figure, render_footnote};
use types::{FootnoteMark, ImageRef};

const MAX_IMAGE: u64 = 8 * 1024 * 1024;

/// Vault used to resolve a relative image path.
#[derive(Clone)]
pub(crate) struct ImageRoots {
    pub vault: Vault,
    pub note: NoteId,
}

impl ImageRoots {
    fn local_path(&self, url: &str) -> Option<PathBuf> {
        let path = self.vault.media_file(&self.note, url).ok()?;
        let len = std::fs::metadata(&path).ok()?.len();
        (len > 0 && len <= MAX_IMAGE).then_some(path)
    }
}

/// Markdown view. `hide_anchors` drops definitions appended for reference lookup.
pub(crate) fn view(
    id: impl Into<gpui_kit::ElementId>,
    source: impl Into<SharedString>,
    images: Option<ImageRoots>,
    hide_anchors: bool,
    cx: &App,
) -> TextView {
    let shielded = shield_details(&source.into());
    let expanded = runebook_preview::expand(&shielded);
    let source = SharedString::from(runebook_preview::style_html(&expanded));
    let links = Arc::new(runebook_preview::link_urls(source.as_ref()));
    let images = Arc::new(images);
    let parser_links = Arc::clone(&links);
    TextView::markdown(id, source)
        .style(note_style(cx))
        .markdown_block_parser(crate::mermaid::parse_block)
        .markdown_block_renderer("mermaid", crate::mermaid::render_block)
        .markdown_block_parser(move |node, cx| parse_extra(node, cx, hide_anchors, &parser_links))
        .markdown_block_renderer("md-heading", render_heading)
        .markdown_block_renderer("md-rule", render_rule)
        .markdown_block_renderer("md-skip", |_, _, _| div())
        .markdown_block_renderer("md-link-def", render_link_def)
        .markdown_block_renderer("md-footnote", {
            let images = Arc::clone(&images);
            move |node, _, cx| render_footnote(node, &images, cx)
        })
        .markdown_block_renderer("md-details", {
            let images = Arc::clone(&images);
            move |node, _, cx| render_details(node, &images, cx)
        })
        .markdown_block_renderer("md-figure", {
            let images = Arc::clone(&images);
            move |node, _, cx| render_figure(node, &images, cx)
        })
        .markdown_block_renderer("md-deflist", {
            let images = Arc::clone(&images);
            move |node, _, cx| render_deflist(node, &images, cx)
        })
        .plugin(FootnoteMark)
        .plugin(HtmlInline)
        .plugin(crate::math::MathBlock)
        .plugin(crate::math::MathLine)
        .plugin(ImageRef {
            links,
            images: Arc::clone(&images),
        })
}

/// One heading scale for every preview.
///
/// The scale and the paragraph gap come from the active theme.
/// Lower headings match the body. Code text uses the theme code color.
fn note_style(cx: &App) -> TextViewStyle {
    let body = px(crate::theme::body_font_size());
    let spacing = crate::theme::note_spacing();
    let heading_1 = spacing.heading_1;
    let heading_2 = spacing.heading_2;
    let mut style = TextViewStyle {
        paragraph_gap: rems(spacing.paragraph_gap),
        heading_base_font_size: body,
        heading_font_size: Some(Arc::new(move |level, base| match level {
            1 => base * heading_1,
            2 => base * heading_2,
            _ => base,
        })),
        highlight_theme: cx.theme().highlight_theme.clone(),
        ..TextViewStyle::default()
    };
    if let Some(color) = code_color(cx) {
        style.inline_code.color = Some(color);
        style.code_block.text.color = Some(color);
    }
    style
}

fn heading_scale(level: u8) -> f32 {
    let spacing = crate::theme::note_spacing();
    match level {
        1 => spacing.heading_1,
        2 => spacing.heading_2,
        _ => 1.,
    }
}

/// The theme color for a syntax name, when the theme sets one.
fn syntax_color(cx: &App, name: &str) -> Option<gpui_kit::Hsla> {
    cx.theme()
        .highlight_theme
        .style
        .syntax
        .style(name)
        .and_then(|style| style.color)
}

/// Inline code and a fence with no grammar use this color.
fn code_color(cx: &App) -> Option<gpui_kit::Hsla> {
    syntax_color(cx, "text.literal").or_else(|| syntax_color(cx, "string"))
}

fn render_heading(node: &MarkdownNode, _: &mut Window, cx: &mut App) -> gpui_kit::AnyElement {
    let level = node.data::<u8>().copied().unwrap_or(1);
    let body = px(crate::theme::body_font_size());
    let color = syntax_color(cx, "title").unwrap_or(cx.theme().foreground);
    div()
        .whitespace_normal()
        .text_size(body * heading_scale(level))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(color)
        .child(node.as_text().to_string())
        .into_any_element()
}

#[derive(Clone)]
struct Figure {
    url: String,
    alt: String,
}

struct Details {
    summary: String,
    body: String,
    starts_open: bool,
}

struct DefList {
    items: Vec<(String, String)>,
}

struct Footnote {
    id: String,
    body: String,
}

struct LinkDef {
    label: String,
    url: String,
}

fn parse_extra(
    node: &markdown_ast::Node,
    cx: &MarkdownParseContext<'_>,
    hide: bool,
    links: &HashMap<String, String>,
) -> Option<MarkdownNode> {
    if let Some(figure) = figure(node, links) {
        let alt = figure.alt.clone();
        return Some(MarkdownNode::new("md-figure", figure).text(alt));
    }
    match node {
        markdown_ast::Node::Heading(heading) => Some(
            MarkdownNode::new("md-heading", heading.depth)
                .text(plain_text(node))
                .markdown(cx.node_source(node).unwrap_or("").to_string()),
        ),
        markdown_ast::Node::Code(code) => details_code(code),
        markdown_ast::Node::ThematicBreak(_) => Some(MarkdownNode::new("md-rule", ()).text("")),
        markdown_ast::Node::Html(html) => html_block(&html.value),
        markdown_ast::Node::FootnoteDefinition(def) => {
            if hide {
                return Some(MarkdownNode::new("md-skip", ()).text(""));
            }
            let raw = cx.node_source(node).unwrap_or("");
            let body = strip_footnote(raw);
            let id = def.identifier.clone();
            Some(
                MarkdownNode::new(
                    "md-footnote",
                    Footnote {
                        id: id.clone(),
                        body,
                    },
                )
                .text(id),
            )
        }
        markdown_ast::Node::Definition(def) => {
            if hide {
                return Some(MarkdownNode::new("md-skip", ()).text(""));
            }
            let label = def.identifier.clone();
            Some(
                MarkdownNode::new(
                    "md-link-def",
                    LinkDef {
                        label: label.clone(),
                        url: def.url.clone(),
                    },
                )
                .text(label),
            )
        }
        _ => None,
    }
}

fn details_code(code: &markdown_ast::Code) -> Option<MarkdownNode> {
    let lang = code.lang.as_deref()?.trim();
    if !lang.eq_ignore_ascii_case(DETAILS_FENCE) {
        return None;
    }
    let details = details_parts(&code.value)?;
    let summary = details.summary.clone();
    let markdown = code.value.clone();
    Some(
        MarkdownNode::new("md-details", details)
            .text(summary)
            .markdown(markdown),
    )
}

fn html_block(html: &str) -> Option<MarkdownNode> {
    let trimmed = html.trim();
    if trimmed.starts_with("<!--") && trimmed.ends_with("-->") {
        return Some(MarkdownNode::new("md-skip", ()).text(""));
    }
    if let Some(items) = runebook_preview::def_list(html) {
        let text = items
            .iter()
            .map(|(term, _)| term.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Some(MarkdownNode::new("md-deflist", DefList { items }).text(text));
    }
    if let Some((url, alt)) = runebook_preview::figure_html(html) {
        return Some(
            MarkdownNode::new(
                "md-figure",
                Figure {
                    url,
                    alt: alt.clone(),
                },
            )
            .text(alt),
        );
    }
    let details = details_parts(html)?;
    let summary = details.summary.clone();
    Some(MarkdownNode::new("md-details", details).text(summary))
}

fn figure(node: &markdown_ast::Node, links: &HashMap<String, String>) -> Option<Figure> {
    let markdown_ast::Node::Paragraph(paragraph) = node else {
        return None;
    };
    let [child] = paragraph.children.as_slice() else {
        return None;
    };
    match child {
        markdown_ast::Node::Image(image) => Some(Figure {
            url: image.url.clone(),
            alt: image.alt.clone(),
        }),
        markdown_ast::Node::ImageReference(image) => {
            let url = links.get(&image.identifier.to_ascii_lowercase())?.clone();
            Some(Figure {
                url,
                alt: image.alt.clone(),
            })
        }
        _ => None,
    }
}

fn render_rule(_: &MarkdownNode, _: &mut Window, cx: &mut App) -> gpui_kit::AnyElement {
    let border = cx.theme().border;
    div()
        .w_full()
        .py_2()
        .child(div().w_full().h(px(1.)).bg(border))
        .into_any_element()
}

fn render_link_def(node: &MarkdownNode, _: &mut Window, cx: &mut App) -> gpui_kit::AnyElement {
    let muted = cx.theme().muted_foreground;
    let text = node
        .data::<LinkDef>()
        .map(|def| format!("[{}]: {}", def.label, def.url))
        .unwrap_or_default();
    div()
        .text_base()
        .text_color(muted)
        .child(text)
        .into_any_element()
}

struct HtmlInline;

#[cfg(test)]
mod tests;
