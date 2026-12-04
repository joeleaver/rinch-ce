//! `push_undo_stop`: an explicit boundary in the undo history.

use rinch_code_editor_model::{EditorModel, Highlighter, Theme};
use rinch_code_editor_syntax::PlainHighlighter;

fn model(text: &str) -> EditorModel {
    let hl: Box<dyn Highlighter> = Box::new(PlainHighlighter::new(Theme::builder().build()));
    EditorModel::from_text(text, hl)
}

#[test]
fn a_typing_run_undoes_as_one_step_without_a_stop() {
    let mut m = model("");
    m.insert("a");
    m.insert("b");
    m.insert("c");
    m.undo();
    assert_eq!(m.text(), "");
}

#[test]
fn a_stop_splits_the_typing_run_in_two() {
    let mut m = model("");
    m.insert("a");
    m.insert("b");
    m.push_undo_stop();
    m.insert("c");
    m.undo();
    assert_eq!(m.text(), "ab");
    m.undo();
    assert_eq!(m.text(), "");
}

#[test]
fn a_stop_changes_neither_the_text_nor_the_selection_nor_the_version() {
    let mut m = model("abc");
    m.set_cursor(2);
    let (version, selection) = (m.version(), *m.selections().primary());
    m.push_undo_stop();
    assert_eq!(m.text(), "abc");
    assert_eq!(m.version(), version);
    assert_eq!(*m.selections().primary(), selection);
    assert!(!m.can_undo());
}
