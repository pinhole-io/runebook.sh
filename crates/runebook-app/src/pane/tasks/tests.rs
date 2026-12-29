use super::{Listed, arrange, draft};
use runebook::{NoteId, TaskDate};

fn row(id: &str, line: u32, checked: bool, due: Option<&str>) -> Listed {
    Listed {
        id: NoteId::parse(id).expect("id"),
        line,
        checked,
        text: id.to_string(),
        due: due.and_then(TaskDate::parse),
    }
}

#[test]
fn open_tasks_sort_by_due_date_then_note() {
    let (rows, more) = arrange(
        vec![
            row("b", 0, false, None),
            row("a", 1, false, Some("2026-12-01")),
            row("a", 0, true, Some("2026-11-01")),
            row("a", 2, false, Some("2026-11-02")),
        ],
        false,
    );
    assert!(!more);
    let order: Vec<_> = rows.iter().map(|row| (row.id.as_str(), row.line)).collect();
    assert_eq!(order, vec![("a", 2), ("a", 1), ("b", 0)]);
}

#[test]
fn a_due_date_becomes_a_calendar_day() {
    let date = super::naive_due("2026-11-02").expect("date");
    assert_eq!(date.to_string(), "2026-11-02");
    assert!(super::naive_due("").is_none());
    assert!(super::naive_due("2026-13-01").is_none());
}

#[test]
fn show_done_keeps_a_checked_task() {
    let (rows, _) = arrange(vec![row("a", 0, true, Some("2026-11-01"))], true);
    assert_eq!(rows.len(), 1);
    assert!(draft("wash", "").is_ok());
    assert!(draft("wash", "2026-11-02").is_ok());
    assert!(draft("  ", "").is_err());
    assert!(draft("wash", "2026-13-01").is_err());
}
