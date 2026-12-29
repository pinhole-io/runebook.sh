use super::*;

#[test]
fn kbd_becomes_a_private_link() {
    assert_eq!(
        style_html("Press <kbd>Ctrl</kbd> now.\n"),
        "Press [Ctrl](#rb-html-kbd) now.\n"
    );
}

#[test]
fn a_bracket_in_a_key_stays_inside_the_label() {
    assert_eq!(style_html("<kbd>a]b</kbd>"), "[a\\]b](#rb-html-kbd)");
}

#[test]
fn inline_code_tag_becomes_a_code_span() {
    assert_eq!(style_html("<code>a*b</code>"), "`a*b`");
}

#[test]
fn pre_becomes_a_fenced_block() {
    let source = "<pre><code class=\"language-py\">\nprint(1)\n</code></pre>\n";
    assert_eq!(style_html(source), "```py\nprint(1)\n```\n");
}

#[test]
fn entities_in_pre_become_characters() {
    let source = "<pre>&lt;tag&gt;</pre>\n";
    assert_eq!(style_html(source), "```\n<tag>\n```\n");
}

#[test]
fn an_em_dash_stays_prose() {
    let source = "The—dash stays prose.\n";
    assert_eq!(style_html(source), source);
}

#[test]
fn a_rule_tag_becomes_a_thematic_break() {
    assert_eq!(style_html("<hr/>\n"), "---\n");
    assert_eq!(style_html("A<hr>B"), "A\n\n---\n\nB");
}

#[test]
fn cite_and_quote_use_italic_and_quotes() {
    assert_eq!(style_html("<cite>Book</cite>"), "<em>Book</em>");
    assert_eq!(style_html("<q>hi</q>"), "“hi”");
}

#[test]
fn a_link_and_an_image_become_markdown() {
    assert_eq!(
        style_html("<a href=\"https://example.com\">Ex</a>"),
        "[Ex](https://example.com)"
    );
    assert_eq!(style_html("<img src=\"/a.png\" alt=\"A\">"), "![A](/a.png)");
}

#[test]
fn code_keeps_the_tags_inside_it() {
    let fenced = "```\n<kbd>Ctrl</kbd>\n```\n";
    assert_eq!(style_html(fenced), fenced);
    let inline = "`<kbd>Ctrl</kbd>`";
    assert_eq!(style_html(inline), inline);
    let indented = "    <kbd>Ctrl</kbd>\n";
    assert_eq!(style_html(indented), indented);
    let comment = "<!-- <kbd>x</kbd> -->";
    assert_eq!(style_html(comment), comment);
}

#[test]
fn a_definition_list_keeps_each_term() {
    let html = "<dl><dt>Term</dt><dd>Means <em>this</em>.</dd></dl>";
    let items = def_list(html).expect("list");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].0, "Term");
    assert_eq!(items[0].1, "Means <em>this</em>.");
}

#[test]
fn a_figure_uses_the_caption() {
    let html = "<figure><img src=\"/a.png\" alt=\"Alt\"><figcaption>Caption</figcaption></figure>";
    assert_eq!(
        figure_html(html),
        Some(("/a.png".to_string(), "Caption".to_string()))
    );
}
