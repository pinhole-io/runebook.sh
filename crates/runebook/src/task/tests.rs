use super::*;

fn day(text: &str) -> TaskDate {
    TaskDate::parse(text).expect("test date")
}

#[test]
fn task_line_toggle_covers_open_done_indent_and_a_normal_line() {
    let today = day("2026-11-01");
    assert_eq!(
        toggle_task_line("- [ ] wash", today),
        Some("- [x] wash ✅ 2026-11-01".to_string())
    );
    assert_eq!(
        toggle_task_line("- [x] wash ✅ 2026-11-01", today),
        Some("- [ ] wash".to_string())
    );
    assert_eq!(
        toggle_task_line("- [X] wash", today),
        Some("- [ ] wash".to_string())
    );
    assert_eq!(
        toggle_task_line("  * [ ] wash", today),
        Some("  * [x] wash ✅ 2026-11-01".to_string())
    );
    assert_eq!(
        toggle_task_line("+ [x] wash ✅ 2026-11-01", today),
        Some("+ [ ] wash".to_string())
    );
    assert_eq!(toggle_task_line("# Not a task", today), None);
    let open = parse_task_line("- [ ] wash").unwrap();
    assert!(!open.checked);
    assert_eq!(open.text, "wash");
    let done = parse_task_line("- [x] wash").unwrap();
    assert!(done.checked);
}

#[test]
fn toggle_keeps_the_due_date_and_writes_the_done_date() {
    let today = day("2026-11-01");
    assert_eq!(
        toggle_task_line("- [ ] wash 📅 2026-11-02", today),
        Some("- [x] wash 📅 2026-11-02 ✅ 2026-11-01".to_string())
    );
    assert_eq!(
        toggle_task_line("- [x] wash 📅 2026-11-02 ✅ 2026-11-01", today),
        Some("- [ ] wash 📅 2026-11-02".to_string())
    );
}

#[test]
fn a_bad_date_stays_in_the_description() {
    let task = parse_task_line("- [ ] wash 📅 2026-13-01").unwrap();
    assert_eq!(task.due, None);
    assert_eq!(task.text, "wash 📅 2026-13-01");
    assert!(TaskDate::parse("2023-02-29").is_none());
    assert!(TaskDate::parse("1900-02-29").is_none());
    assert_eq!(
        TaskDate::parse("2000-02-29").unwrap().to_string(),
        "2000-02-29"
    );
    assert!(TaskDate::parse("0000-01-01").is_none());
}

#[test]
fn numbered_markers_are_tasks() {
    let today = day("2026-11-01");
    assert_eq!(
        toggle_task_line("1. [ ] first", today),
        Some("1. [x] first ✅ 2026-11-01".to_string())
    );
    assert_eq!(
        toggle_task_line("2) [x] second ✅ 2026-11-01", today),
        Some("2) [ ] second".to_string())
    );
}

#[test]
fn rewrite_changes_the_words_and_the_due_date() {
    let line = "- [x] wash 📅 2026-11-02 ✅ 2026-11-01";
    let next = rewrite_task(line, "fold", Some(day("2026-12-01"))).unwrap();
    assert_eq!(next, "- [x] fold 📅 2026-12-01 ✅ 2026-11-01");
}

#[test]
fn insert_puts_a_task_on_its_own_line() {
    let line = new_task_line("wash", Some(day("2026-11-02")));
    assert_eq!(line, "- [ ] wash 📅 2026-11-02");
    assert_eq!(
        insert_task_at("Hello", 5, &line),
        "Hello\n- [ ] wash 📅 2026-11-02\n"
    );
    assert_eq!(
        insert_task_at("# Day\n\n", 7, &line),
        "# Day\n\n- [ ] wash 📅 2026-11-02\n"
    );
    assert_eq!(
        insert_task_at("Hello", 2, "- [ ] wash"),
        "He\n- [ ] wash\nllo"
    );
}

#[test]
fn a_fence_hides_a_task_line() {
    let body = "```\n- [ ] hidden\n```\n- [ ] shown\n";
    let tasks = collect_tasks(body);
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].line, 3);
    assert_eq!(tasks[0].text, "shown");
    assert!(!tasks[0].checked);
}

#[test]
fn toggle_body_line_flips_one_line() {
    let today = day("2026-11-01");
    let body = "# Day\n\n- [ ] wash\n";
    let next = toggle_body_line(body, 2, today).unwrap();
    assert_eq!(next, "# Day\n\n- [x] wash ✅ 2026-11-01\n");
    assert!(toggle_body_line(body, 0, today).is_none());
}
