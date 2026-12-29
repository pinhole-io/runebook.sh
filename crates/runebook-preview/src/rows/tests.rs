use super::*;

fn row_texts(source: &str) -> Vec<&str> {
    split_rows(source)
        .into_iter()
        .map(|row| source[row.start..row.end].trim_matches(['\n', '\r']))
        .collect()
}

#[test]
fn empty_note_has_no_rows() {
    assert!(split_rows("").is_empty());
    assert!(split_rows("\n\n").is_empty());
}

#[test]
fn a_heading_after_a_table_needs_room() {
    let source = "| A | B |\n| --- | --- |\n\n## Next\n";
    let rows = row_texts(source);
    assert!(heading_needs_room(Some(rows[0]), rows[1]));
}

#[test]
fn a_heading_after_text_needs_room() {
    assert!(heading_needs_room(Some("A paragraph."), "## Next"));
}

#[test]
fn the_first_heading_stays_flush() {
    assert!(!heading_needs_room(None, "# Title"));
}

#[test]
fn a_heading_after_a_heading_stays_close() {
    assert!(!heading_needs_room(Some("# One"), "## Two"));
}

#[test]
fn heading_paragraph_and_list_are_separate_rows() {
    let source = "# Test Series\n\nA small hierarchy.\n\n- alpha one\n- beta two\n";
    assert_eq!(
        row_texts(source),
        vec![
            "# Test Series",
            "A small hierarchy.",
            "- alpha one",
            "- beta two"
        ]
    );
}

#[test]
fn wrapped_paragraph_stays_one_row() {
    let source = "alpha line\nstill alpha\n\n# Next\n";
    assert_eq!(row_texts(source), vec!["alpha line\nstill alpha", "# Next"]);
}

#[test]
fn list_continuation_stays_with_the_item() {
    let source = "- one\n  continued\n- two\n";
    assert_eq!(row_texts(source), vec!["- one\n  continued", "- two"]);
}

#[test]
fn nested_list_is_its_own_row() {
    let source = "- one\n  - nested\n";
    assert_eq!(row_texts(source), vec!["- one", "  - nested"]);
}

#[test]
fn fence_keeps_inner_blank_line() {
    let source = "```mermaid\ngraph TD\n\nA-->B\n```\n\nAfter\n";
    assert_eq!(
        row_texts(source),
        vec!["```mermaid\ngraph TD\n\nA-->B\n```", "After"]
    );
}

#[test]
fn unclosed_fence_runs_to_the_end() {
    let source = "```\nstill code\n\n# not a heading\n";
    assert_eq!(
        row_texts(source),
        vec!["```\nstill code\n\n# not a heading"]
    );
}

#[test]
fn table_is_one_row() {
    let source = "| a | b |\n| --- | --- |\n| 1 | 2 |\n\nAfter\n";
    assert_eq!(
        row_texts(source),
        vec!["| a | b |\n| --- | --- |\n| 1 | 2 |", "After"]
    );
}

#[test]
fn quote_lines_group() {
    let source = "> one\n> two\n\nplain\n";
    assert_eq!(row_texts(source), vec!["> one\n> two", "plain"]);
}
#[test]
fn setext_heading_stays_with_its_text() {
    let source = "Title\n===\n\n---\n";
    assert_eq!(row_texts(source), vec!["Title\n===", "---"]);
}

#[test]
fn dash_after_a_paragraph_is_a_setext_heading() {
    let source = "Section\n---\n\nNext\n";
    assert_eq!(row_texts(source), vec!["Section\n---", "Next"]);
}

#[test]
fn indented_code_keeps_an_inner_blank_line() {
    let source = "    one\n\n    two\n\nAfter\n";
    assert_eq!(row_texts(source), vec!["    one\n\n    two", "After"]);
}

#[test]
fn quote_keeps_a_blank_line_between_paragraphs() {
    let source = "> one\n\n> two\n\nplain\n";
    assert_eq!(row_texts(source), vec!["> one\n\n> two", "plain"]);
}

#[test]
fn loose_list_continuation_stays_with_the_item() {
    let source = "- one\n\n  continued\n- two\n";
    assert_eq!(row_texts(source), vec!["- one\n\n  continued", "- two"]);
}

#[test]
fn details_block_keeps_the_blank_line() {
    let source = "<details>\n<summary>Click to expand</summary>\n\nBody\n\n</details>\n\nAfter\n";
    assert_eq!(
        row_texts(source),
        vec![
            "<details>\n<summary>Click to expand</summary>\n\nBody\n\n</details>",
            "After"
        ]
    );
}

#[test]
fn math_fence_stays_one_row() {
    let source = "$$\ne = mc^2\n$$\n\nAfter\n";
    assert_eq!(row_texts(source), vec!["$$\ne = mc^2\n$$", "After"]);
}

#[test]
fn footnote_definition_is_its_own_row() {
    let source = "See.[^note]\n\n[^note]: The note.\n    more\n\nNext\n";
    assert_eq!(
        row_texts(source),
        vec!["See.[^note]", "[^note]: The note.\n    more", "Next"]
    );
}

#[test]
fn link_definition_keeps_a_title_line() {
    let source = "[id]: https://example.com\n  \"Title\"\n\nAfter\n";
    assert_eq!(
        row_texts(source),
        vec!["[id]: https://example.com\n  \"Title\"", "After"]
    );
}

#[test]
fn nested_list_pad_follows_the_marker() {
    assert_eq!(list_pad("- top\n"), 0.);
    assert_eq!(list_pad("  - nested\n"), 16.);
}
