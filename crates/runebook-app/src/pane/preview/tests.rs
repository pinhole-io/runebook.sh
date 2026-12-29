use super::row_source;

#[test]
fn a_task_row_keeps_the_label_and_drops_the_box() {
    let (checked, shown) = row_source("- [x] Completed task\n");
    assert_eq!(checked, Some(true));
    assert_eq!(shown, "Completed task\n");
    let (checked, shown) = row_source("- [ ] Incomplete task\n");
    assert_eq!(checked, Some(false));
    assert_eq!(shown, "Incomplete task\n");
    let (checked, shown) = row_source("- [ ] Buy milk 📅 2026-11-02\n");
    assert_eq!(checked, Some(false));
    assert_eq!(shown, "Buy milk · 2026-11-02\n");
    let (checked, shown) = row_source("  * [X] Nested\n");
    assert_eq!(checked, Some(true));
    assert_eq!(shown, "Nested\n");
}

#[test]
fn a_normal_row_stays_unchanged() {
    let (checked, shown) = row_source("# Task list\n");
    assert_eq!(checked, None);
    assert_eq!(shown, "# Task list\n");
}
