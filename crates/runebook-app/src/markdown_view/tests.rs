use super::*;

#[test]
fn details_keeps_the_summary_and_the_body() {
    let html = "<details>\n<summary>Click to expand</summary>\n\nBody\n\n</details>";
    let details = details_parts(html).expect("details");
    assert_eq!(details.summary, "Click to expand");
    assert_eq!(details.body, "Body");
}

#[test]
fn shielded_details_keep_the_summary_and_the_sentence() {
    let source = "\
<details>
<summary>Click to expand</summary>

Some Markdown renderers allow inline HTML, but support varies.

</details>

After.
";
    let shielded = shield_details(source);
    assert!(shielded.ends_with("After.\n"));
    let details = details_parts(&fence_html(&shielded)).expect("details");
    assert_eq!(details.summary, "Click to expand");
    assert_eq!(
        details.body,
        "Some Markdown renderers allow inline HTML, but support varies."
    );
}

#[test]
fn code_fence_keeps_a_details_tag() {
    let source = "```\n<details>\n</details>\n```\n";
    assert_eq!(shield_details(source), source);
}

#[test]
fn a_curly_apostrophe_stays_prose() {
    let source = "Someone’s notes stay prose.\n";
    assert_eq!(shield_details(source), source);
}

#[test]
fn unclosed_details_stays_literal() {
    let source = "<details>\n<summary>Click to expand</summary>\n\nStill open.\n";
    assert_eq!(shield_details(source), source);
}

fn fence_html(source: &str) -> String {
    let ticks = source.chars().take_while(|ch| *ch == '`').count();
    let rest = source[ticks..]
        .strip_prefix("runebook-details\n")
        .expect("info");
    let close = format!("\n{}", "`".repeat(ticks));
    let end = rest.rfind(&close).expect("close");
    rest[..end].to_string()
}

#[test]
fn a_javascript_fence_has_a_grammar() {
    let config = gpui_kit::component::highlighter::LanguageRegistry::singleton()
        .language("javascript")
        .expect("javascript");
    assert!(config.language.is_some());
}

#[test]
fn footnote_body_drops_the_marker_and_the_indent() {
    let body = strip_footnote("[^note]: First\n    second\n");
    assert_eq!(body, "First\nsecond");
}

#[test]
fn data_image_decodes_png_base64() {
    let image = data_image("data:image/png;base64,iVBORw0KGgo=").expect("png");
    assert_eq!(image.format(), ImageFormat::Png);
    assert_eq!(image.bytes(), b"\x89PNG\r\n\x1a\n");
}
