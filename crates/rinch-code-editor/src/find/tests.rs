//! The find widget mounted in a whole editor over a mock document: the
//! shortcuts, the fields, the buttons, and the keyboard passing between the
//! text and the widget.

use rinch::core::{
    EventHandlerId, KeyEventData, NodeHandle, Signal, dispatch_event, dispatch_input_event,
    dispatch_key_handler,
};
use rinch_code_editor_model::{Grid, Selection};

use crate::EditorDocument;
use crate::render::compute_match_rects;
use crate::test_mount::{Mounted, press, press_ctrl, styles_under};

/// The first node under `node` whose `attr` is `value`.
fn by_attr(node: &NodeHandle, attr: &str, value: &str) -> Option<NodeHandle> {
    if node.get_attribute(attr).as_deref() == Some(value) {
        return Some(node.clone());
    }
    node.children().iter().find_map(|c| by_attr(c, attr, value))
}

/// The node one of whose children has `attr` = `value`.
fn parent_of(node: &NodeHandle, attr: &str, value: &str) -> Option<NodeHandle> {
    let children = node.children();
    if children
        .iter()
        .any(|c| c.get_attribute(attr).as_deref() == Some(value))
    {
        return Some(node.clone());
    }
    children.iter().find_map(|c| parent_of(c, attr, value))
}

fn el(ed: &Mounted, label: &str) -> NodeHandle {
    by_attr(&ed.root, "aria-label", label)
        .or_else(|| by_attr(&ed.root, "title", label))
        .unwrap_or_else(|| panic!("no element labelled {label:?}"))
}

fn handler(node: &NodeHandle, attr: &str) -> EventHandlerId {
    let id = node.get_attribute(attr).expect("a handler");
    EventHandlerId(id.parse().expect("a handler id"))
}

fn click(ed: &Mounted, label: &str) {
    assert!(dispatch_event(handler(&el(ed, label), "data-rid")));
}

fn type_into(ed: &Mounted, label: &str, text: &str) {
    let field = el(ed, label);
    assert!(dispatch_input_event(
        handler(&field, "data-oninput"),
        text.into()
    ));
}

/// A key pressed in a widget field; whether the widget took it.
fn key_in(ed: &Mounted, label: &str, key: KeyEventData) -> bool {
    dispatch_key_handler(handler(&el(ed, label), "data-onkeydown"), &key)
}

fn key(k: &str) -> KeyEventData {
    KeyEventData::new(k, k)
}

fn widget_open(ed: &Mounted) -> bool {
    let widget = el(ed, "Find and replace");
    widget
        .get_attribute("style")
        .unwrap()
        .contains("display:flex")
}

fn count(ed: &Mounted) -> String {
    let span = by_attr(&ed.root, "aria-live", "polite").expect("the count");
    span.text_content().unwrap_or_default()
}

/// How many match highlights are drawn (each reads `--rce-find-match`).
fn highlights(ed: &Mounted) -> usize {
    styles_under(&ed.root)
        .iter()
        .filter(|s| s.contains("--rce-find-match"))
        .count()
}

fn selected(ed: &Mounted) -> Option<std::ops::Range<usize>> {
    ed.handle.primary_selection().map(|s| s.start()..s.end())
}

#[test]
fn ctrl_f_opens_seeded_with_the_word_at_the_caret_and_takes_the_keyboard() {
    let ed = Mounted::mount("let cat = cat;", Signal::new(false));
    assert!(!widget_open(&ed));
    ed.handle.set_cursor(5);
    assert!(press_ctrl("f"));
    assert!(widget_open(&ed));
    assert_eq!(
        selected(&ed),
        Some(4..7),
        "the first match from the caret's word"
    );
    assert_eq!(count(&ed), "1 of 2");
    assert_eq!(highlights(&ed), 2);
    // The editor let go of the keyboard, so the field gets the keys.
    assert!(!press("x"));
    assert_eq!(ed.handle.text(), "let cat = cat;");
}

#[test]
fn ctrl_f_again_selects_the_occurrence_at_the_caret() {
    let ed = Mounted::mount("let cat = cat;", Signal::new(false));
    ed.handle.set_cursor(5);
    press_ctrl("f");
    key_in(&ed, "Find", key("Escape"));
    // The same word, so the query does not change; the selection still must.
    ed.handle.set_cursor(11);
    press_ctrl("f");
    assert_eq!(selected(&ed), Some(10..13));
    assert_eq!(count(&ed), "2 of 2");
}

#[test]
fn a_seed_is_escaped_in_regex_mode() {
    let ed = Mounted::mount("a.b axb", Signal::new(false));
    press_ctrl("f");
    click(&ed, "Use regular expression (Alt+R)");
    key_in(&ed, "Find", key("Escape"));
    let ctx = ed.handle.find_ctx().unwrap();
    ctx.model
        .borrow_mut()
        .set_selections(rinch_code_editor_model::Selections::single(Selection::new(
            0, 3,
        )));
    press_ctrl("f");
    assert_eq!(count(&ed), "1 of 1", "`a.b` literally, not `a` any `b`");
}

#[test]
fn typing_a_query_selects_from_where_the_search_began() {
    // The caret is in punctuation, so nothing is seeded.
    let ed = Mounted::mount("ab -- ab abc", Signal::new(false));
    ed.handle.set_cursor(4);
    press_ctrl("f");
    assert_eq!(count(&ed), "No results");
    type_into(&ed, "Find", "ab");
    assert_eq!(
        selected(&ed),
        Some(6..8),
        "the first match at or after the caret"
    );
    type_into(&ed, "Find", "abc");
    assert_eq!(selected(&ed), Some(9..12));
    type_into(&ed, "Find", "ab");
    // Every keystroke searches from where the search began (Monaco's start
    // position), so going back to `ab` goes back to its first match.
    assert_eq!(selected(&ed), Some(6..8), "from the start, not run ahead");
    assert_eq!(count(&ed), "2 of 3");
    type_into(&ed, "Find", "zzz");
    assert_eq!(count(&ed), "No results");
}

#[test]
fn enter_and_shift_enter_step_through_matches_and_wrap() {
    let ed = Mounted::mount("x x x", Signal::new(false));
    press_ctrl("f");
    type_into(&ed, "Find", "x");
    assert_eq!(selected(&ed), Some(0..1));
    assert!(key_in(&ed, "Find", key("Enter")));
    assert_eq!(selected(&ed), Some(2..3));
    let shift_enter = key("Enter").with_modifiers(false, true, false, false);
    assert!(key_in(&ed, "Find", shift_enter.clone()));
    assert!(key_in(&ed, "Find", shift_enter));
    assert_eq!(selected(&ed), Some(4..5), "wrapped to the last");
    click(&ed, "Next match");
    assert_eq!(selected(&ed), Some(0..1));
    // Ordinary typing is the field's own.
    assert!(!key_in(&ed, "Find", key("a")));
}

#[test]
fn toggles_change_what_matches() {
    let ed = Mounted::mount("Cat cat concat", Signal::new(false));
    press_ctrl("f");
    type_into(&ed, "Find", "cat");
    assert_eq!(count(&ed), "1 of 3");
    click(&ed, "Match case (Alt+C)");
    // Searching again moves the selection off `Cat`, no longer a match.
    assert_eq!(count(&ed), "1 of 2");
    let alt_w = KeyEventData::new("w", "KeyW").with_modifiers(false, false, true, false);
    assert!(key_in(&ed, "Find", alt_w));
    assert_eq!(count(&ed), "1 of 1");
    assert_eq!(selected(&ed), Some(4..7));
    click(&ed, "Use regular expression (Alt+R)");
    type_into(&ed, "Find", "ca(");
    assert_eq!(count(&ed), "Invalid regex");
}

#[test]
fn replace_then_replace_all_as_one_undo_step() {
    let ed = Mounted::mount("a cat, a cat, a cat", Signal::new(false));
    assert!(press_ctrl("h"));
    type_into(&ed, "Find", "cat");
    type_into(&ed, "Replace", "dog");
    assert_eq!(selected(&ed), Some(2..5));
    assert!(
        key_in(&ed, "Replace", key("Enter")),
        "Enter in the replace field replaces"
    );
    assert_eq!(ed.handle.text(), "a dog, a cat, a cat");
    assert_eq!(selected(&ed), Some(9..12), "and moves on");
    click(&ed, "Replace all (Ctrl+Alt+Enter)");
    assert_eq!(ed.handle.text(), "a dog, a dog, a dog");
    assert_eq!(count(&ed), "No results");
    // Escape gives the keyboard back to the text; one undo takes back all.
    assert!(key_in(&ed, "Replace", key("Escape")));
    assert!(!widget_open(&ed));
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "a dog, a cat, a cat");
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "a cat, a cat, a cat");
}

#[test]
fn escape_closes_and_the_text_takes_keys_again() {
    let ed = Mounted::mount("abc", Signal::new(false));
    press_ctrl("f");
    type_into(&ed, "Find", "b");
    assert_eq!(highlights(&ed), 1);
    assert!(key_in(&ed, "Find", key("Escape")));
    assert!(!widget_open(&ed));
    assert_eq!(highlights(&ed), 0, "no highlights while closed");
    assert!(press("x"), "the editor has the keyboard back");
    assert_eq!(ed.handle.text(), "axc", "typed over the selected match");
}

#[test]
fn f3_steps_with_the_widget_closed_and_opens_it_with_nothing_to_find() {
    let ed = Mounted::mount("q q", Signal::new(false));
    assert!(press("F3"));
    assert!(widget_open(&ed), "nothing to find yet: F3 opens the widget");
    type_into(&ed, "Find", "q");
    key_in(&ed, "Find", key("Escape"));
    ed.handle.set_cursor(0);
    assert!(press("F3"));
    assert_eq!(selected(&ed), Some(0..1));
    assert!(press("F3"));
    assert_eq!(selected(&ed), Some(2..3));
    assert!(!widget_open(&ed));
}

#[test]
fn a_read_only_editor_finds_but_never_replaces() {
    let ed = Mounted::mount("cat cat", Signal::new(true));
    assert!(press_ctrl("h"));
    let row = parent_of(&ed.root, "title", "Replace all (Ctrl+Alt+Enter)").unwrap();
    assert!(row.get_attribute("style").unwrap().contains("display:none"));
    type_into(&ed, "Find", "cat");
    assert_eq!(count(&ed), "1 of 2");
    click(&ed, "Replace all (Ctrl+Alt+Enter)");
    assert_eq!(ed.handle.text(), "cat cat");
}

#[test]
fn another_document_is_searched_afresh() {
    let a = EditorDocument::new("cat", "");
    let b = EditorDocument::new("dog cat cat", "");
    let ed = Mounted::mount_props(crate::CodeEditor {
        document: Some(a),
        handle: Some(crate::EditorHandle::new()),
        ..Default::default()
    });
    press_ctrl("f");
    type_into(&ed, "Find", "cat");
    assert_eq!(count(&ed), "1 of 1");
    ed.handle.set_document(&b);
    assert_eq!(highlights(&ed), 2);
}

#[test]
fn match_rects_cover_the_visible_lines_only_and_split_across_lines() {
    let ctx_text = "ab\ncd\nab\nab";
    let ed = Mounted::mount(ctx_text, Signal::new(false));
    let ctx = ed.handle.find_ctx().unwrap();
    let m = ctx.model.borrow();
    let grid = Grid::new(1.0, 20.0, 4);
    // `b\nc` spans lines 0 and 1: one rect each.
    let rects = compute_match_rects(&m, &[1..4, 6..8, 9..11], &grid, 0..3);
    let lines: Vec<_> = rects.iter().map(|r| r.line).collect();
    assert_eq!(lines, [0, 1, 2], "the match on line 3 is out of view");
    assert!(rects.iter().all(|r| !r.current));
    drop(m);
    ctx.model
        .borrow_mut()
        .set_selections(rinch_code_editor_model::Selections::single(Selection::new(
            6, 8,
        )));
    let m = ctx.model.borrow();
    let current = 6..8;
    let rects = compute_match_rects(&m, &[current], &grid, 0..4);
    assert!(rects[0].current, "the selection's match is the current one");
}
