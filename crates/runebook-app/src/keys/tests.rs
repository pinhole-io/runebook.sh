use std::collections::BTreeMap;

use gpui_kit::{
    Action, KeyBinding, KeyContext, Keymap, Keystroke, NoAction, OperatingSystem, Unbind,
};

use super::{
    COMMANDS, CONTEXT, Change, ChordFault, DIALOG, changes, commit, resolve, validate_chord,
};
use crate::{InsertTask, NewNote, OpenVault, SaveNote, ToggleNoteView};

#[test]
fn ctrl_n_in_runebook_runs_new_note() {
    let keymap = keymap_after(&[defaults()]);
    let matched = match_chord(&keymap, "ctrl-n", &[CONTEXT]);
    assert!(matched[0].action().partial_eq(&NewNote));
}

#[test]
fn ctrl_n_inside_a_dialog_does_not_run_new_note() {
    let keymap = keymap_after(&[defaults()]);
    let matched = match_chord(&keymap, "ctrl-n", &[CONTEXT, DIALOG]);
    assert!(matched.is_empty());
}

#[test]
fn a_second_rebind_leaves_only_the_latest_chord() {
    let defaults = defaults();
    let mut custom = defaults.clone();
    custom[0] = vec!["ctrl-m".to_string()];
    let keymap = keymap_after(&[defaults.clone(), custom, defaults]);
    let matched = match_chord(&keymap, "ctrl-n", &[CONTEXT]);
    assert_eq!(matched.len(), 1);
    assert!(matched[0].action().partial_eq(&NewNote));
    assert!(match_chord(&keymap, "ctrl-m", &[CONTEXT]).is_empty());
    assert!(match_chord(&keymap, "ctrl-n", &[CONTEXT, DIALOG]).is_empty());
}

#[test]
fn a_shared_chord_is_rejected() {
    let mut keys = BTreeMap::new();
    let err = commit(&mut keys, "save_note", "ctrl-n", OperatingSystem::Linux).unwrap_err();
    assert_eq!(
        err,
        ChordFault::Conflict {
            command: "command.new_note",
        }
    );
    assert!(keys.is_empty());
}

#[test]
fn a_chord_longer_than_the_limit_is_rejected() {
    let mut keys = BTreeMap::new();
    let err = commit(
        &mut keys,
        "new_note",
        &"a".repeat(65),
        OperatingSystem::Linux,
    )
    .unwrap_err();
    assert_eq!(err, ChordFault::TooLong);
    let err =
        validate_chord("ctrl-a ctrl-b ctrl-c ctrl-d ctrl-e", OperatingSystem::Linux).unwrap_err();
    assert_eq!(err, ChordFault::TooLong);
    assert!(keys.is_empty());
}

#[test]
fn an_unknown_id_stays_in_the_map_and_is_skipped() {
    let mut keys = BTreeMap::new();
    keys.insert("not_a_command".to_string(), vec!["ctrl-1".to_string()]);
    let slots = resolve(&keys, OperatingSystem::Linux);
    assert_eq!(slots[0].chords, vec!["ctrl-n".to_string()]);
    assert!(keys.contains_key("not_a_command"));
}

fn defaults() -> Vec<Vec<String>> {
    COMMANDS
        .iter()
        .map(|command| {
            command
                .defaults
                .iter()
                .map(|chord| (*chord).to_string())
                .collect()
        })
        .collect()
}

fn keymap_after(tables: &[Vec<Vec<String>>]) -> Keymap {
    let mut keymap = Keymap::default();
    let mut previous = vec![Vec::new(); COMMANDS.len()];
    for table in tables {
        for change in changes(&previous, table) {
            apply_change(&mut keymap, &change);
        }
        previous.clone_from(table);
    }
    keymap
}

fn apply_change(keymap: &mut Keymap, change: &Change) {
    match change {
        Change::Bind { index, chord } => {
            let chord = leak(chord);
            match index {
                0 => keymap.add_bindings([
                    KeyBinding::new(chord, NewNote, Some(CONTEXT)),
                    KeyBinding::new(chord, NoAction, Some(DIALOG)),
                ]),
                1 => keymap.add_bindings([
                    KeyBinding::new(chord, SaveNote, Some(CONTEXT)),
                    KeyBinding::new(chord, NoAction, Some(DIALOG)),
                ]),
                2 => keymap.add_bindings([
                    KeyBinding::new(chord, OpenVault, Some(CONTEXT)),
                    KeyBinding::new(chord, NoAction, Some(DIALOG)),
                ]),
                3 => keymap.add_bindings([
                    KeyBinding::new(chord, ToggleNoteView, Some(CONTEXT)),
                    KeyBinding::new(chord, NoAction, Some(DIALOG)),
                ]),
                _ => keymap.add_bindings([
                    KeyBinding::new(chord, InsertTask, Some(CONTEXT)),
                    KeyBinding::new(chord, NoAction, Some(DIALOG)),
                ]),
            }
        }
        Change::Unbind { index, chord } => {
            let chord = leak(chord);
            let name = match index {
                0 => NewNote.name(),
                1 => SaveNote.name(),
                2 => OpenVault.name(),
                3 => ToggleNoteView.name(),
                _ => InsertTask.name(),
            };
            keymap.add_bindings([KeyBinding::new(chord, Unbind(name.into()), Some(CONTEXT))]);
        }
    }
}

fn match_chord(keymap: &Keymap, chord: &'static str, stack: &[&str]) -> Vec<KeyBinding> {
    let contexts: Vec<KeyContext> = stack
        .iter()
        .map(|name| KeyContext::parse(name).expect("test context"))
        .collect();
    keymap
        .bindings_for_input(&[Keystroke::parse(chord).expect("test chord")], &contexts)
        .0
        .into_iter()
        .collect()
}

fn leak(chord: &str) -> &'static str {
    Box::leak(chord.to_string().into_boxed_str())
}
