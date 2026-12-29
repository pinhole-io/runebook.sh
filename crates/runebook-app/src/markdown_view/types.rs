use super::detail::text_key;
use super::render_decode::figure_source;
use super::*;

pub(super) struct DetailState {
    pub(super) open: HashSet<u64>,
    pub(super) shut: HashSet<u64>,
}

pub(super) struct SourcePiece<'a> {
    pub(super) body: &'a str,
    pub(super) raw: &'a str,
}

pub(super) struct FootnoteMark;

impl MarkdownPlugin for FootnoteMark {
    fn name(&self) -> &str {
        "fn-ref"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::FootnoteReference(note) = node else {
            return None;
        };
        let label = if note.identifier.is_empty() {
            note.label.clone().unwrap_or_default()
        } else {
            note.identifier.clone()
        };
        Some(MarkdownNode::new("fn-ref", ()).text(label))
    }

    fn render(
        &self,
        node: &MarkdownNode,
        _: &mut Window,
        cx: &mut App,
    ) -> impl gpui_kit::IntoElement {
        div()
            .text_xs()
            .text_color(cx.theme().link)
            .child(node.as_text().to_string())
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let size = context.font_size() * (2. / 3.);
        Some(
            InlineElement::new(
                div()
                    .text_size(size)
                    .line_height(size)
                    .text_color(cx.theme().link)
                    .child(node.as_text().to_string()),
            )
            .with_baseline(context.font_size()),
        )
    }
}

pub(super) struct ImageRef {
    pub(super) links: Arc<HashMap<String, String>>,
    pub(super) images: Arc<Option<ImageRoots>>,
}

impl MarkdownPlugin for ImageRef {
    fn name(&self) -> &str {
        "img-ref"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        match node {
            markdown_ast::Node::Image(image) => {
                let alt = image.alt.clone();
                Some(
                    MarkdownNode::new(
                        "img-ref",
                        Figure {
                            url: image.url.clone(),
                            alt: alt.clone(),
                        },
                    )
                    .text(alt),
                )
            }
            markdown_ast::Node::ImageReference(image) => {
                let url = self
                    .links
                    .get(&image.identifier.to_ascii_lowercase())?
                    .clone();
                let alt = image.alt.clone();
                Some(
                    MarkdownNode::new(
                        "img-ref",
                        Figure {
                            url,
                            alt: alt.clone(),
                        },
                    )
                    .text(alt),
                )
            }
            _ => None,
        }
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        let figure = node.data::<Figure>()?;
        let source = figure_source(&figure.url, self.images.as_ref())?;
        Some(InlineElement::new(
            img(source)
                .id(SharedString::from(format!("in-{}", text_key(&figure.url))))
                .h(px(18.))
                .object_fit(ObjectFit::Contain),
        ))
    }
}
