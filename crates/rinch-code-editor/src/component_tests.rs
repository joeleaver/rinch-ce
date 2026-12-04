//! The whole component, mounted over a mock document: what only shows once the
//! props, the effects and the DOM are wired together.

use std::cell::RefCell;
use std::rc::Rc;

use rinch::core::{
    Component, KeyEventData, NodeHandle, RenderScope, Signal, dispatch_keyboard_event,
};
use rinch_core::dom::mock::MockDomDocument;
use rinch_core::dom::traits::{DomDocument, DomTree};

use crate::{CodeEditor, EditorHandle, focus};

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
        let doc = Rc::new(RefCell::new(MockDomDocument::new()));
        let body = doc.borrow().body();
        let mut scope = RenderScope::new(doc.clone() as Rc<RefCell<dyn DomDocument>>, body);
        let handle = EditorHandle::new();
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
