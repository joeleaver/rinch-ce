//! The whole component, mounted over a mock document: what only shows once the
//! props, the effects and the DOM are wired together.

use std::cell::RefCell;
use std::rc::Rc;

use rinch::core::{
    Component, KeyEventData, NodeHandle, RenderScope, Signal, dispatch_keyboard_event,
};
use rinch_core::dom::mock::MockDomDocument;
use rinch_core::dom::traits::{DomDocument, DomTree};

use crate::styles::STOP_RENDERING_LINE_AFTER;
use crate::{CodeEditor, CollaborativeHandle, EditorHandle, Selection, blur_all, focus};

/// A mounted editor and what a test reaches it through.
struct Mounted {
    _doc: Rc<RefCell<MockDomDocument>>,
    /// `Option` so `Drop` can take it: disposing consumes the scope.
    scope: Option<RenderScope>,
    root: NodeHandle,
    handle: EditorHandle,
}

impl Mounted {
    fn mount(text: &str, read_only: Signal<bool>) -> Self {
        Self::mount_with(text, read_only, EditorHandle::new())
    }

    fn mount_with(text: &str, read_only: Signal<bool>, handle: EditorHandle) -> Self {
        let doc = Rc::new(RefCell::new(MockDomDocument::new()));
        let body = doc.borrow().body();
        let mut scope = RenderScope::new(doc.clone() as Rc<RefCell<dyn DomDocument>>, body);
        let root = CodeEditor {
            text: text.to_string(),
            read_only,
            handle: Some(handle.clone()),
            ..Default::default()
        }
        .render(&mut scope, &[]);
        scope.body_handle().append_child(&root);
        // Give it the keyboard, as a click would.
        focus::focus(focus::newest().expect("the editor registered itself"));
        Self {
            _doc: doc,
            scope: Some(scope),
            root,
            handle,
        }
    }

    fn aria_readonly(&self) -> Option<String> {
        self.root.get_attribute("aria-readonly")
    }
}

impl Drop for Mounted {
    fn drop(&mut self) {
        if let Some(scope) = self.scope.take() {
            scope.dispose();
        }
    }
}

fn press(key: &str) -> bool {
    dispatch_keyboard_event(&KeyEventData::new(key, key))
}

fn press_shift(key: &str) -> bool {
    dispatch_keyboard_event(&KeyEventData::new(key, key).with_modifiers(false, true, false, false))
}

fn press_ctrl(key: &str) -> bool {
    dispatch_keyboard_event(&KeyEventData::new(key, key).with_modifiers(true, false, false, false))
}

#[test]
fn the_read_only_prop_switches_editing_off_and_on_without_a_remount() {
    let read_only = Signal::new(false);
    let ed = Mounted::mount("", read_only);
    assert_eq!(ed.aria_readonly().as_deref(), Some("false"));
    assert!(press("a"));
    assert_eq!(ed.handle.text(), "a");

    read_only.set(true);
    assert_eq!(ed.aria_readonly().as_deref(), Some("true"));
    assert!(press("b"), "an edit key is still claimed");
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "a", "nothing typed or undone");

    read_only.set(false);
    assert_eq!(ed.aria_readonly().as_deref(), Some("false"));
    assert!(press("c"));
    assert_eq!(ed.handle.text(), "ac");
    // The same mounted editor kept its history through the round trip: one
    // undo step per side of it, since switching closed the typing run.
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "a");
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "");
}

#[test]
fn an_editor_mounted_read_only_refuses_edits_from_the_first_key() {
    let ed = Mounted::mount("fixed", Signal::new(true));
    assert_eq!(ed.aria_readonly().as_deref(), Some("true"));
    assert!(press("x"));
    assert!(press("Backspace"));
    assert_eq!(ed.handle.text(), "fixed");
}

#[test]
fn tab_out_of_a_read_only_editor_hands_the_next_keys_on() {
    // rinch moves its focus ring on an unclaimed Tab, but the editor's
    // interceptor runs before anything else; if the editor kept the keyboard,
    // Enter on the control the ring landed on would never reach it.
    let ed = Mounted::mount("fixed", Signal::new(true));
    assert!(press("ArrowRight"), "focused: keys are the editor's");
    assert!(!press("Tab"), "Tab is left to the runtime");
    assert!(
        !press("Enter"),
        "and the next key is not the editor's either"
    );
    assert!(!press("ArrowRight"));
    assert_eq!(ed.handle.selection(), None, "no caret left to publish");
}

#[test]
fn an_editable_editor_keeps_tab_and_the_keyboard() {
    let ed = Mounted::mount("", Signal::new(false));
    assert!(press("Tab"));
    assert_eq!(ed.handle.text(), "\t");
    assert!(press("a"), "still focused");
    assert_eq!(ed.handle.text(), "\ta");
}

// ---- the handle -----------------------------------------------------------

fn lines(n: usize) -> String {
    vec!["line"; n].join("\n")
}

#[test]
fn a_plain_handle_leaves_recording_off() {
    let ed = Mounted::mount("", Signal::new(false));
    assert!(press("a"));
    assert_eq!(ed.handle.text(), "a");
    assert_eq!(ed.handle.has_local_changes(), Some(false));
}

#[test]
fn a_collaborative_handle_records_every_local_change() {
    let collab = CollaborativeHandle::new();
    let _ed = Mounted::mount_with("", Signal::new(false), collab.editor());
    assert!(collab.is_attached(), "the same editor, through Deref");
    assert!(press("a"));
    assert!(press("b"));
    assert!(!collab.take_local_changes().is_empty());
    assert!(collab.take_local_changes().is_empty(), "drained");
}

#[test]
fn set_cursor_at_places_one_caret_by_line_and_column() {
    let ed = Mounted::mount(&lines(100), Signal::new(false));
    // "line\n" is five chars, so line 60 column 2 is offset 302.
    ed.handle.set_cursor_at(60, 2);
    assert_eq!(ed.handle.primary_selection(), Some(Selection::cursor(302)));
    // Typing lands there: the editor kept the keyboard it already had.
    assert!(press("X"));
    assert!(ed.handle.text().contains("\nliXne\n"));
}

#[test]
fn set_cursor_at_clamps_the_line_and_the_column() {
    let ed = Mounted::mount("ab\ncd", Signal::new(false));
    ed.handle.set_cursor_at(0, 99);
    assert_eq!(
        ed.handle.primary_selection(),
        Some(Selection::cursor(2)),
        "end of line 0"
    );
    ed.handle.set_cursor_at(99, 0);
    assert_eq!(
        ed.handle.primary_selection(),
        Some(Selection::cursor(5)),
        "end of document"
    );
    ed.handle.set_cursor(99);
    assert_eq!(ed.handle.primary_selection(), Some(Selection::cursor(5)));
}

#[test]
fn set_cursor_collapses_a_selection_and_reveals_the_caret() {
    let ed = Mounted::mount(&lines(100), Signal::new(false));
    assert!(press_shift("ArrowDown"));
    ed.handle.set_cursor_at(80, 0);
    assert_eq!(ed.handle.primary_selection(), Some(Selection::cursor(400)));
    // The mock document is never laid out, so the reveal waits for a layout.
    assert!(ed.handle.reveal_pending());
}

#[test]
fn a_user_move_cancels_a_reveal_still_waiting_for_layout() {
    let ed = Mounted::mount(&lines(100), Signal::new(false));
    ed.handle.reveal_line(80);
    assert!(ed.handle.reveal_pending());
    assert!(press("ArrowDown"));
    assert!(!ed.handle.reveal_pending(), "the user has gone elsewhere");
}

#[test]
fn reveal_line_leaves_the_caret_alone() {
    let ed = Mounted::mount(&lines(100), Signal::new(false));
    ed.handle.reveal_line(80);
    assert_eq!(ed.handle.primary_selection(), Some(Selection::cursor(0)));
}

#[test]
fn a_caret_past_a_long_lines_rendering_cap_lifts_the_cap() {
    let long = "a".repeat(STOP_RENDERING_LINE_AFTER + 50);
    let ed = Mounted::mount(&long, Signal::new(false));
    assert_eq!(ed.handle.render_cap(), Some(STOP_RENDERING_LINE_AFTER));
    ed.handle.set_cursor_at(0, 10);
    assert_eq!(
        ed.handle.render_cap(),
        Some(STOP_RENDERING_LINE_AFTER),
        "short of the cap"
    );
    ed.handle.set_cursor_at(0, STOP_RENDERING_LINE_AFTER + 10);
    assert_eq!(ed.handle.render_cap(), Some(usize::MAX));
}

#[test]
fn focus_gives_the_editor_the_keyboard() {
    let ed = Mounted::mount("", Signal::new(false));
    blur_all();
    assert!(!press("a"), "unfocused: the key is not the editor's");
    assert_eq!(ed.handle.selection(), None);
    ed.handle.focus();
    assert!(press("a"));
    assert_eq!(ed.handle.text(), "a");
    assert!(ed.handle.selection().is_some());
}

#[test]
fn primary_selection_answers_while_unfocused() {
    let ed = Mounted::mount("abc", Signal::new(false));
    ed.handle.set_cursor(2);
    blur_all();
    assert_eq!(ed.handle.selection(), None, "no caret to publish");
    assert_eq!(ed.handle.primary_selection(), Some(Selection::cursor(2)));
}

#[test]
fn a_detached_handle_ignores_every_control() {
    let handle = EditorHandle::new();
    handle.set_cursor_at(3, 3);
    handle.reveal_line(3);
    handle.focus();
    assert_eq!(handle.primary_selection(), None);
    assert_eq!(handle.text(), "");
}

#[test]
fn unmounting_stops_a_reveal_still_waiting_for_layout() {
    use rinch_core::timer::virtual_time;
    virtual_time::install();
    let ed = Mounted::mount(&lines(100), Signal::new(false));
    ed.handle.reveal_line(80);
    assert!(ed.handle.reveal_pending());
    drop(ed);
    let left = virtual_time::take_due(std::time::Duration::from_secs(60), u64::MAX);
    virtual_time::uninstall();
    assert_eq!(left, None, "no retry timer outlives the editor");
}
