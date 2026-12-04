//! A key is one edit, however many events it arrives as.
//!
//! Since rinch #337 the interceptor hears a key's *release* as well as its
//! press, spelled identically and told apart only by [`KeyEventKind`]. A mapping
//! that ignored the kind applied every key twice — one Enter, two line breaks;
//! one letter, two letters — wherever the backend delivers releases, which is a
//! real desktop keyboard and the debug channel's `key_press` (rinch-ce#8).

use rinch::core::{KeyEventData, KeyEventKind};
use rinch_code_editor_model::{EditorModel, Grid, PlainHighlighter};

use super::apply;
use crate::styles::LINE_HEIGHT;
use crate::theme::dark_tokens as dark_theme;

fn model() -> EditorModel {
    EditorModel::from_text("ab", Box::new(PlainHighlighter::new(dark_theme())))
}

/// Press then release, as a physical keystroke arrives.
fn keystroke(m: &mut EditorModel, key: &str) {
    let grid = Grid::new(1.0, LINE_HEIGHT, 4);
    for kind in [KeyEventKind::Down, KeyEventKind::Up] {
        let ev = KeyEventData::new(key, key).with_kind(kind);
        apply(m, &grid, &ev, 20);
    }
}

#[test]
fn one_enter_is_one_line_break() {
    let mut m = model();
    m.set_cursor(1);
    keystroke(&mut m, "Enter");
    assert_eq!(m.buffer().text(), "a\nb");
}

#[test]
fn one_letter_is_one_letter() {
    let mut m = model();
    m.set_cursor(2);
    keystroke(&mut m, "c");
    assert_eq!(m.buffer().text(), "abc");
}

#[test]
fn one_backspace_deletes_one_character() {
    let mut m = model();
    m.set_cursor(2);
    keystroke(&mut m, "Backspace");
    assert_eq!(m.buffer().text(), "a");
}

#[test]
fn a_release_is_not_claimed() {
    let mut m = model();
    let grid = Grid::new(1.0, LINE_HEIGHT, 4);
    let ev = KeyEventData::new("Enter", "Enter").with_kind(KeyEventKind::Up);
    assert_eq!(apply(&mut m, &grid, &ev, 20), None);
}

/// One press, with modifiers, and what `apply` answered.
fn press(m: &mut EditorModel, key: &str, ctrl: bool, shift: bool) -> Option<bool> {
    let grid = Grid::new(1.0, LINE_HEIGHT, 4);
    let ev = KeyEventData::new(key, key)
        .with_kind(KeyEventKind::Down)
        .with_modifiers(ctrl, shift, false, false);
    apply(m, &grid, &ev, 20)
}

#[test]
fn a_read_only_editor_claims_every_edit_key_and_changes_nothing() {
    // Claimed, not passed through: an edit key that fell through to the
    // runtime would reach whatever else listens for it, which in a read-only
    // pane is never what the user meant.
    //
    // Two typed steps and one undone first, so undo and redo both have
    // something to do: with an empty history they would change nothing even
    // if read-only did not refuse them.
    let mut m = model();
    m.set_cursor(2);
    m.insert("c");
    m.insert("\n");
    m.undo();
    assert_eq!(m.buffer().text(), "abc");
    m.set_read_only(true);
    crate::clipboard::forget_copy();
    for (key, ctrl, shift) in [
        ("c", false, false),
        ("Space", false, false),
        ("Enter", false, false),
        ("Backspace", false, false),
        ("Delete", false, false),
        ("x", true, false),
        ("v", true, false),
        ("z", true, false),
        ("z", true, true),
        ("y", true, false),
    ] {
        assert_eq!(press(&mut m, key, ctrl, shift), Some(false), "{key}");
    }
    assert_eq!(m.buffer().text(), "abc");
    assert!(
        !crate::clipboard::has_copied(),
        "a read-only cut must not write the clipboard either"
    );
}

#[test]
fn a_read_only_editor_leaves_tab_to_the_runtime() {
    let mut m = model();
    m.set_read_only(true);
    assert_eq!(press(&mut m, "Tab", false, false), None);
    m.set_read_only(false);
    assert_eq!(press(&mut m, "Tab", false, false), Some(true));
}

#[test]
fn a_read_only_editor_still_moves_and_selects() {
    let mut m = model();
    m.set_cursor(0);
    m.set_read_only(true);
    assert_eq!(press(&mut m, "ArrowRight", false, true), Some(true));
    assert_eq!(press(&mut m, "ArrowRight", false, true), Some(true));
    assert_eq!(m.selections().primary().range(), 0..2);
    assert_eq!(press(&mut m, "a", true, false), Some(true), "select all");
}
