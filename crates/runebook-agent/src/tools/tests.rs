use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

struct TempVault {
    path: PathBuf,
    vault: Vault,
}

impl TempVault {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("runebook-archivist-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let vault = Vault::create(&path, "Notes").unwrap();
        Self { path, vault }
    }
}

impl Drop for TempVault {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn rejects_a_note_id_that_leaves_the_vault() {
    let temp = TempVault::new();
    let err = read_note(&temp.vault, &json!({ "id": "../secret" })).unwrap_err();
    assert!(err.contains("invalid note id"), "{err}");
    assert!(!err.contains(temp.path.to_string_lossy().as_ref()));
    assert!(!temp.path.join("secret.md").exists());
}

#[test]
fn create_write_search_and_delete_a_note() {
    let temp = TempVault::new();
    let vault = &temp.vault;
    create_note(
        vault,
        &json!({ "id": "journal/day", "contents": "The red lantern." }),
    )
    .unwrap();
    write_note(
        vault,
        &json!({ "id": "journal/day", "contents": "The blue lantern." }),
    )
    .unwrap();

    let found = search_notes(vault, &json!({ "query": "Blue Lantern" })).unwrap();
    let value = found.value;
    assert_eq!(value["hits"][0]["id"], "journal/day");
    assert!(
        value["hits"][0]["excerpt"]
            .as_str()
            .unwrap()
            .contains("blue")
    );

    let listed = list_notes(vault, &json!({})).unwrap().value;
    let listed_text = listed.to_string();
    assert!(listed_text.contains("journal/day"), "{listed_text}");
    assert!(!listed_text.contains(temp.path.to_string_lossy().as_ref()));

    delete_note(vault, &json!({ "id": "journal/day" })).unwrap();
    let missing = read_note(vault, &json!({ "id": "journal/day" })).unwrap_err();
    assert!(missing.contains("note not found"), "{missing}");
    assert!(!missing.contains(temp.path.to_string_lossy().as_ref()));
}

#[test]
fn write_note_keeps_a_kind_header() {
    let temp = TempVault::new();
    let vault = &temp.vault;
    let original = runebook::encode_note(runebook::NoteKind::Speech, "Hello.\n");
    create_note(vault, &json!({ "id": "talk", "contents": original })).unwrap();
    write_note(vault, &json!({ "id": "talk", "contents": "Goodbye.\n" })).unwrap();
    let text = vault.read(&NoteId::parse("talk").unwrap()).unwrap();
    assert_eq!(
        runebook::decode_note(&text),
        (runebook::NoteKind::Speech, "Goodbye.\n")
    );
}

#[test]
fn open_note_selects_an_existing_note() {
    let temp = TempVault::new();
    let vault = &temp.vault;
    create_note(
        vault,
        &json!({ "id": "journal/day", "contents": "The blue lantern." }),
    )
    .unwrap();
    let opened = open_note(vault, &json!({ "id": "journal/day" })).unwrap();
    let text = opened.value.to_string();
    assert_eq!(opened.value["ok"], true);
    assert_eq!(opened.value["id"], "journal/day");
    assert_eq!(
        opened.changes,
        vec![VaultChange::Opened(NoteId::parse("journal/day").unwrap())]
    );
    assert!(!text.contains(temp.path.to_string_lossy().as_ref()));

    let missing = open_note(vault, &json!({ "id": "missing" })).unwrap_err();
    assert!(!missing.contains(temp.path.to_string_lossy().as_ref()));
}
