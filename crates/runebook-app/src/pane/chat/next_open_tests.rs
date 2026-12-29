use super::next_open_note;
use crate::archivist::VaultChange;
use runebook::NoteId;

fn note(id: &str) -> NoteId {
    NoteId::parse(id).expect("test note id")
}

#[test]
fn next_open_note_keeps_the_current_note() {
    let current = note("alpha");
    assert_eq!(
        next_open_note(Some(current.clone()), &[], Some(note("welcome"))),
        Some(current)
    );
}

#[test]
fn next_open_note_switches_on_opened() {
    let opened = note("beta");
    assert_eq!(
        next_open_note(
            Some(note("alpha")),
            &[VaultChange::Opened(opened.clone())],
            Some(note("welcome")),
        ),
        Some(opened)
    );
}

#[test]
fn next_open_note_adopts_a_write_when_nothing_is_open() {
    let wrote = note("beta");
    assert_eq!(
        next_open_note(None, &[VaultChange::Wrote(wrote.clone())], None),
        Some(wrote)
    );
}

#[test]
fn next_open_note_falls_back_after_a_delete() {
    let current = note("alpha");
    let fallback = note("beta");
    assert_eq!(
        next_open_note(
            Some(current.clone()),
            &[VaultChange::DeletedNote(current)],
            Some(fallback.clone()),
        ),
        Some(fallback)
    );
}

#[test]
fn next_open_note_is_none_when_the_index_is_empty() {
    let current = note("alpha");
    assert_eq!(
        next_open_note(
            Some(current.clone()),
            &[VaultChange::DeletedNote(current)],
            None,
        ),
        None
    );
}
