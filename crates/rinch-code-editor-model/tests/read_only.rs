//! Read-only mode: every edit the user can make is refused, everything that
//! only reads or moves the caret keeps working, and a collaborator's edit still
//! lands (it is the embedder's, not the user's).

use rinch_code_editor_model::{
    EditorModel, Grid, Highlighter, Motion, Selection, Selections, Splice, Theme,
};
use rinch_code_editor_syntax::PlainHighlighter;

fn model(text: &str) -> EditorModel {
    let theme = Theme::builder().build();
    let hl: Box<dyn Highlighter> = Box::new(PlainHighlighter::new(theme));
    EditorModel::from_text(text, hl)
}

fn read_only(text: &str) -> EditorModel {
    let mut m = model(text);
    m.set_read_only(true);
    m
}

fn grid() -> Grid {
    Grid::new(1.0, 20.0, 4)
}

#[test]
fn a_model_is_editable_until_asked_otherwise() {
    let m = model("abc");
    assert!(!m.is_read_only());
}

#[test]
fn every_user_edit_is_refused_and_changes_nothing() {
    let mut m = read_only("hello\nworld");
    m.set_selections(Selections::single(Selection::new(1, 4)));
    let version = m.version();

    assert!(m.insert("x").is_none(), "typing");
    assert!(m.insert("pasted text").is_none(), "a multi-char insert");
    assert!(m.insert("\n").is_none(), "Enter");
    assert!(m.backspace().is_none(), "Backspace");
    assert!(m.delete_forward().is_none(), "Delete");
    assert!(m.cut().is_none(), "cut");
    assert!(m.paste("pasted", false, None).is_none(), "paste");
    assert!(m.paste("line\n", true, None).is_none(), "whole-line paste");

    assert_eq!(m.text(), "hello\nworld");
    assert_eq!(m.version(), version, "a refused edit is not a change");
    assert_eq!(
        *m.selections().primary(),
        Selection::new(1, 4),
        "a refused edit leaves the selection where it was"
    );
}

#[test]
fn undo_and_redo_are_refused_but_the_history_is_kept() {
    let mut m = model("abc");
    m.set_cursor(3);
    m.insert("d");
    m.insert("\n");
    m.undo();
    assert_eq!(m.text(), "abcd");

    m.set_read_only(true);
    assert!(
        m.undo().is_none(),
        "undo changes the text, so it is an edit"
    );
    assert!(m.redo().is_none(), "so does redo");
    assert_eq!(m.text(), "abcd");

    // Back to editable: the same history is still there, both ways.
    m.set_read_only(false);
    assert!(m.redo().is_some());
    assert_eq!(m.text(), "abcd\n");
    assert!(m.undo().is_some());
    assert!(m.undo().is_some());
    assert_eq!(m.text(), "abc");
}

#[test]
fn caret_motion_selection_and_copy_still_work() {
    let mut m = read_only("one two\nthree");

    m.move_cursors(&grid(), Motion::WordRight, false);
    assert_eq!(m.selections().primary().head, 3);
    m.move_cursors(&grid(), Motion::Down(1), true);
    assert_eq!(m.selections().primary().range(), 3..11);

    let payload = m.clipboard_payload(false);
    assert_eq!(payload.text, " two\nthr");

    m.set_cursor(5);
    assert_eq!(m.selections().primary().head, 5);
}

#[test]
fn a_remote_edit_still_lands() {
    // Read-only is about the person at this editor. A collaborator's edit is
    // the embedder replaying the shared document, and refusing it would split
    // this replica from everyone else's.
    let mut m = read_only("hello world");
    m.record_local_changes(true);
    let summary = m.apply_remote(&[Splice::new(6, 5, "there")]);
    assert!(summary.is_some());
    assert_eq!(m.text(), "hello there");
}

#[test]
fn nothing_refused_is_recorded_for_publication() {
    let mut m = read_only("abc");
    m.record_local_changes(true);
    m.set_cursor(1);
    m.insert("x");
    m.backspace();
    m.paste("y", false, None);
    assert!(!m.has_local_changes());
}

#[test]
fn switching_read_only_closes_the_typing_run() {
    // "ab" typed, read-only on and off, "c" typed: two undo steps, not one —
    // the switch is a boundary like a caret move.
    let mut m = model("");
    m.insert("a");
    m.insert("b");
    m.set_read_only(true);
    m.set_read_only(false);
    m.insert("c");
    m.undo();
    assert_eq!(m.text(), "ab");
}
