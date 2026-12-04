//! Mounting a whole `CodeEditor` over a mock document, for the tests that
//! need the props, the effects and the DOM wired together.

use std::cell::RefCell;
use std::rc::Rc;

use rinch::core::{
    Component, KeyEventData, NodeHandle, RenderScope, Signal, dispatch_keyboard_event,
};
use rinch_core::dom::mock::MockDomDocument;
use rinch_core::dom::traits::{DomDocument, DomTree};

use crate::{CodeEditor, EditorHandle, focus};

/// A mounted editor and what a test reaches it through.
pub(crate) struct Mounted {
    _doc: Rc<RefCell<MockDomDocument>>,
    /// `Option` so `Drop` can take it: disposing consumes the scope.
    scope: Option<RenderScope>,
    pub(crate) root: NodeHandle,
    pub(crate) handle: EditorHandle,
}

impl Mounted {
    pub(crate) fn mount(text: &str, read_only: Signal<bool>) -> Self {
        Self::mount_with(text, read_only, EditorHandle::new())
    }

    pub(crate) fn mount_with(text: &str, read_only: Signal<bool>, handle: EditorHandle) -> Self {
        Self::mount_props(CodeEditor {
            text: text.to_string(),
            read_only,
            handle: Some(handle),
            ..Default::default()
        })
    }

    /// Mount with any props. `props.handle` must be set: it is how a test
    /// reaches the editor.
    pub(crate) fn mount_props(props: CodeEditor) -> Self {
        let handle = props.handle.clone().expect("a test editor needs a handle");
        let doc = Rc::new(RefCell::new(MockDomDocument::new()));
        let body = doc.borrow().body();
        let mut scope = RenderScope::new(doc.clone() as Rc<RefCell<dyn DomDocument>>, body);
        let root = props.render(&mut scope, &[]);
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

    pub(crate) fn aria_readonly(&self) -> Option<String> {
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

pub(crate) fn press(key: &str) -> bool {
    dispatch_keyboard_event(&KeyEventData::new(key, key))
}

pub(crate) fn press_shift(key: &str) -> bool {
    dispatch_keyboard_event(&KeyEventData::new(key, key).with_modifiers(false, true, false, false))
}

pub(crate) fn press_ctrl(key: &str) -> bool {
    dispatch_keyboard_event(&KeyEventData::new(key, key).with_modifiers(true, false, false, false))
}

/// Every element's `style` under `node`, depth first.
pub(crate) fn styles_under(node: &NodeHandle) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(style) = node.get_attribute("style") {
        out.push(style);
    }
    for child in node.children() {
        out.extend(styles_under(&child));
    }
    out
}
