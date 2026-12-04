//! Switching the document a mounted editor shows: each keeps its own text,
//! undo history, selections, language and scroll; the editor's props apply to
//! whichever is shown; and a document outlives the editor that showed it.

use std::cell::Cell;
use std::rc::Rc;

use rinch::core::Signal;
use rinch_code_editor_model::Selection;

use crate::test_mount::{Mounted, press, press_ctrl};
use crate::{CodeEditor, CollaborativeHandle, EditorDocument, EditorHandle};

fn showing(document: &EditorDocument) -> Mounted {
    showing_with(document, Signal::new(false))
}

fn showing_with(document: &EditorDocument, read_only: Signal<bool>) -> Mounted {
    Mounted::mount_props(CodeEditor {
        document: Some(document.clone()),
        read_only,
        handle: Some(EditorHandle::new()),
        ..Default::default()
    })
}

fn lines(n: usize) -> String {
    vec!["line"; n].join("\n")
}

/// Every text node's content under the editor, in document order.
fn drawn_text(ed: &Mounted) -> String {
    fn walk(node: &rinch::core::NodeHandle, out: &mut String) {
        if let Some(t) = node.text_content()
            && node.children().is_empty()
        {
            out.push_str(&t);
        }
        for child in node.children() {
            walk(&child, out);
        }
    }
    let mut out = String::new();
    walk(&ed.root, &mut out);
    out
}

#[test]
fn switching_shows_the_other_documents_text() {
    let a = EditorDocument::new("alpha", "");
    let b = EditorDocument::new("bravo", "");
    let ed = showing(&a);
    assert!(drawn_text(&ed).contains("alpha"));

    ed.handle.set_document(&b);
    assert_eq!(ed.handle.text(), "bravo");
    let drawn = drawn_text(&ed);
    assert!(drawn.contains("bravo"), "{drawn}");
    assert!(!drawn.contains("alpha"), "{drawn}");
    assert_eq!(ed.handle.document(), Some(b.clone()));
    assert!(b.is_shown() && !a.is_shown());
}

#[test]
fn each_document_keeps_its_own_undo_history() {
    let a = EditorDocument::new("", "");
    let b = EditorDocument::new("bravo", "");
    let ed = showing(&a);
    assert!(press("x"));
    assert!(a.can_undo());

    ed.handle.set_document(&b);
    assert!(!b.can_undo(), "b's history is its own, and empty");
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "bravo", "undo in b cannot reach a's edit");
    assert_eq!(a.text(), "x", "a, parked, is untouched");

    ed.handle.set_document(&a);
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "", "a's own undo still works");
}

#[test]
fn typing_after_coming_back_is_a_new_undo_step() {
    let a = EditorDocument::new("", "");
    let b = EditorDocument::new("", "");
    let ed = showing(&a);
    assert!(press("a"));
    assert!(press("b"));
    ed.handle.set_document(&b);
    ed.handle.set_document(&a);
    assert!(press("c"));
    assert!(press_ctrl("z"));
    assert_eq!(a.text(), "ab");
}

#[test]
fn each_document_keeps_its_selection() {
    let a = EditorDocument::new(&lines(100), "");
    let b = EditorDocument::new("bravo", "");
    let ed = showing(&a);
    ed.handle.set_cursor_at(60, 2);
    let at = ed.handle.primary_selection();

    ed.handle.set_document(&b);
    assert_eq!(ed.handle.primary_selection(), Some(Selection::cursor(0)));
    ed.handle.set_document(&a);
    assert_eq!(ed.handle.primary_selection(), at);
}

#[test]
fn each_document_keeps_its_scroll_and_gets_it_back_once_laid_out() {
    let a = EditorDocument::new(&lines(100), "");
    let b = EditorDocument::new(&lines(100), "");
    let ed = showing(&a);
    let scroll_top = ed.handle.scroll_top_signal().expect("mounted");
    scroll_top.set(600.0);

    ed.handle.set_document(&b);
    assert_eq!(a.saved_scroll_top(), Some(600.0), "a was left at 600");
    // The mock has no layout, so b's restore to the top waits for one.
    assert_eq!(ed.handle.pending_restore(), Some((0.0, 0.0)));

    ed.handle.set_document(&a);
    assert_eq!(
        b.saved_scroll_top(),
        Some(0.0),
        "b was never moved off the top, though the viewport still showed a's 600"
    );
    assert_eq!(
        ed.handle.pending_restore(),
        Some((600.0, 0.0)),
        "a's 600 is put back once laid out"
    );
}

#[test]
fn a_restore_still_waiting_for_a_layout_is_what_a_document_is_left_at() {
    // A hidden editor never lays out, so a restore can wait through several
    // switches; each document keeps the view it is meant to have, never the
    // offset the viewport happens to hold.
    let a = EditorDocument::new(&lines(100), "");
    let b = EditorDocument::new(&lines(100), "");
    let c = EditorDocument::new(&lines(100), "");
    let ed = showing(&a);
    ed.handle.scroll_top_signal().expect("mounted").set(600.0);
    ed.handle.set_document(&b);
    ed.handle.set_document(&a);
    ed.handle.set_document(&c);
    assert_eq!(a.saved_scroll_top(), Some(600.0));
    assert_eq!(b.saved_scroll_top(), Some(0.0));
}

#[test]
fn a_go_to_line_before_the_layout_does_not_lose_the_documents_scroll() {
    let a = EditorDocument::new(&lines(100), "");
    let b = EditorDocument::new(&lines(100), "");
    let ed = showing(&a);
    ed.handle.scroll_top_signal().expect("mounted").set(600.0);
    ed.handle.set_document(&b);
    // Replaces b's parked restore to the top, and cannot run either.
    ed.handle.reveal_line(50);
    ed.handle.set_document(&a);
    assert_eq!(b.saved_scroll_top(), Some(0.0), "not a's 600");
}

/// Scroll the editor's viewport as the user would: through its `onscroll`.
fn user_scrolls(ed: &Mounted, top: f64) {
    fn find(node: &rinch::core::NodeHandle) -> Option<usize> {
        if let Some(id) = node.get_attribute("data-onscroll") {
            return id.parse().ok();
        }
        node.children().iter().find_map(find)
    }
    let id = find(&ed.root).expect("the scroll container has an onscroll");
    assert!(rinch_core::events::dispatch_scroll_event(
        rinch_core::events::EventHandlerId(id),
        rinch_core::events::ScrollEvent::new(top, 0.0),
    ));
}

#[test]
fn a_user_scroll_makes_the_viewports_offset_the_documents() {
    // The mock never lays out, so b's restore to 0 stays parked; the user
    // scrolling shows the viewport is live, and where they scrolled to is
    // where b is.
    let a = EditorDocument::new(&lines(100), "");
    let b = EditorDocument::new(&lines(100), "");
    let ed = showing(&a);
    ed.handle.scroll_top_signal().expect("mounted").set(600.0);
    ed.handle.set_document(&b);
    user_scrolls(&ed, 1200.0);
    ed.handle.set_document(&a);
    assert_eq!(b.saved_scroll_top(), Some(1200.0));
}

#[test]
fn a_document_shown_from_the_top_on_an_unscrolled_editor_needs_no_restore() {
    let a = EditorDocument::new("alpha", "");
    let b = EditorDocument::new("bravo", "");
    let ed = showing(&a);
    ed.handle.set_document(&b);
    assert!(!ed.handle.reveal_pending());
}

#[test]
fn the_editors_props_apply_to_whichever_document_it_shows() {
    let a = EditorDocument::new("", "");
    let b = EditorDocument::new("", "");
    let read_only = Signal::new(true);
    let ed = showing_with(&a, read_only);
    ed.handle.set_document(&b);
    press("x");
    assert_eq!(b.text(), "", "read-only came with the editor");

    read_only.set(false);
    assert!(press("y"));
    assert_eq!(b.text(), "y", "and so does switching it off");
    ed.handle.set_document(&a);
    assert!(press("z"));
    assert_eq!(
        a.text(),
        "z",
        "a, shown again, follows the prop as it is now"
    );
}

#[test]
fn switching_fires_on_change() {
    let a = EditorDocument::new("alpha", "");
    let b = EditorDocument::new("bravo", "");
    let fired = Rc::new(Cell::new(0));
    let ed = Mounted::mount_props(CodeEditor {
        document: Some(a.clone()),
        on_change: {
            let fired = fired.clone();
            rinch::core::Callback::new(move || fired.set(fired.get() + 1))
        },
        handle: Some(EditorHandle::new()),
        ..Default::default()
    });
    let before = fired.get();
    ed.handle.set_document(&b);
    assert!(fired.get() > before);
}

#[test]
fn showing_the_document_already_shown_does_nothing() {
    let a = EditorDocument::new("", "");
    let ed = showing(&a);
    assert!(press("x"));
    ed.handle.set_document(&a);
    assert!(press("y"));
    assert!(press_ctrl("z"));
    assert_eq!(a.text(), "", "no undo stop was pushed: one typing run");
}

#[test]
fn an_editor_mounted_with_text_makes_a_document_of_it() {
    let ed = Mounted::mount("first", Signal::new(false));
    let first = ed.handle.document().expect("mounted");
    assert_eq!(first.text(), "first");
    assert!(press("!"));

    let other = EditorDocument::new("other", "");
    ed.handle.set_document(&other);
    assert_eq!(first.text(), "!first", "switching away loses nothing");
    ed.handle.set_document(&first);
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "first");
}

#[test]
fn a_document_outlives_the_editor_that_showed_it() {
    let a = EditorDocument::new("", "");
    let ed = showing(&a);
    assert!(press("x"));
    drop(ed);
    assert!(!a.is_shown(), "given back on unmount");
    assert_eq!(a.text(), "x");

    // Shown again by a new editor, history and all.
    let ed = showing(&a);
    assert_eq!(ed.handle.text(), "x");
    assert!(press_ctrl("z"));
    assert_eq!(a.text(), "");
}

#[test]
fn a_document_remembers_its_scroll_across_a_remount() {
    let a = EditorDocument::new(&lines(100), "");
    let ed = showing(&a);
    ed.handle.scroll_top_signal().expect("mounted").set(400.0);
    drop(ed);
    assert_eq!(a.saved_scroll_top(), Some(400.0));
    let ed = showing(&a);
    assert_eq!(
        ed.handle.pending_restore(),
        Some((400.0, 0.0)),
        "put back once the new editor lays out"
    );
    // Unmounted again before it ever laid out: still 400, not the 0 the new
    // viewport held.
    drop(ed);
    assert_eq!(a.saved_scroll_top(), Some(400.0));
}

#[test]
fn typing_after_a_remount_is_a_new_undo_step() {
    let a = EditorDocument::new("", "");
    let ed = showing(&a);
    assert!(press("a"));
    drop(ed);
    let _ed = showing(&a);
    assert!(press("b"));
    assert!(press_ctrl("z"));
    assert_eq!(a.text(), "a");
}

#[test]
fn a_switched_in_document_takes_the_editors_theme() {
    use crate::EditorTheme;
    let a = EditorDocument::new("alpha", "");
    // Made with the default (dark) tokens.
    let b = EditorDocument::new("bravo", "");
    let ed = Mounted::mount_props(CodeEditor {
        document: Some(a.clone()),
        theme: Signal::new(EditorTheme::light()),
        handle: Some(EditorHandle::new()),
        ..Default::default()
    });
    let tokens = crate::theme::light_tokens();
    let light = tokens.color(tokens.resolve("keyword").foreground());
    assert!(light.is_some());
    assert_ne!(
        b.token_colour("keyword"),
        light,
        "the test needs themes that differ"
    );
    ed.handle.set_document(&b);
    assert_eq!(b.token_colour("keyword"), light);
}

#[test]
#[should_panic(expected = "already shown by another editor")]
fn a_document_is_shown_by_one_editor_at_a_time() {
    let a = EditorDocument::new("", "");
    let b = EditorDocument::new("", "");
    let _one = showing(&a);
    let two = showing(&b);
    two.handle.set_document(&a);
}

#[test]
fn a_failed_switch_leaves_both_editors_as_they_were() {
    let a = EditorDocument::new("alpha", "");
    let b = EditorDocument::new("bravo", "");
    let one = showing(&a);
    let two = showing(&b);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        two.handle.set_document(&a);
    }));
    assert!(r.is_err());
    assert_eq!(one.handle.text(), "alpha");
    assert_eq!(two.handle.text(), "bravo");
    assert_eq!(two.handle.document(), Some(b.clone()));
    assert!(a.is_shown() && b.is_shown());
}

#[test]
#[should_panic(expected = "collaborative editor cannot switch")]
fn a_collaborative_editor_cannot_switch_documents() {
    let collab = CollaborativeHandle::new();
    let _ed = Mounted::mount_with("", Signal::new(false), collab.editor());
    collab.set_document(&EditorDocument::new("", ""));
}

#[test]
fn a_collaborative_editors_recording_stops_with_it() {
    let a = EditorDocument::new("", "");
    let collab = CollaborativeHandle::new();
    let ed = Mounted::mount_props(CodeEditor {
        document: Some(a.clone()),
        handle: Some(collab.editor()),
        ..Default::default()
    });
    assert!(press("x"));
    assert_eq!(collab.editor().has_local_changes(), Some(true));
    drop(ed);

    // Shown next by an ordinary editor, nothing collects local changes, so
    // none may pile up.
    let ed = showing(&a);
    assert!(press("y"));
    assert_eq!(ed.handle.has_local_changes(), Some(false));
}

#[test]
fn a_collaborative_remount_keeps_the_edits_it_has_not_published() {
    let a = EditorDocument::new("", "");
    let collab = CollaborativeHandle::new();
    let mount = || {
        Mounted::mount_props(CodeEditor {
            document: Some(a.clone()),
            handle: Some(collab.editor()),
            ..Default::default()
        })
    };
    let ed = mount();
    assert!(press("x"));
    drop(ed);
    let _ed = mount();
    assert!(
        !collab.take_local_changes().is_empty(),
        "the x typed before the remount still goes out"
    );
}

#[test]
fn a_document_switched_in_from_a_collaborative_editor_stops_recording() {
    let a = EditorDocument::new("", "");
    let collab = CollaborativeHandle::new();
    let ed = Mounted::mount_props(CodeEditor {
        document: Some(a.clone()),
        handle: Some(collab.editor()),
        ..Default::default()
    });
    assert!(press("x"));
    drop(ed);

    let b = EditorDocument::new("", "");
    let ed = showing(&b);
    ed.handle.set_document(&a);
    assert!(press("y"));
    assert_eq!(ed.handle.has_local_changes(), Some(false));
}

#[test]
fn a_detached_handle_has_no_document_and_ignores_a_switch() {
    let handle = EditorHandle::new();
    assert_eq!(handle.document(), None);
    let a = EditorDocument::new("alpha", "");
    handle.set_document(&a);
    assert!(!a.is_shown());
}

#[test]
fn a_document_is_equal_only_to_itself() {
    let a = EditorDocument::new("same", "");
    let b = EditorDocument::new("same", "");
    assert_eq!(a, a.clone());
    assert_ne!(a, b);
    assert_eq!(a.language(), "");
}

#[cfg(feature = "lang-rust")]
#[test]
fn the_language_switches_with_the_document() {
    use crate::test_mount::styles_under;

    let rust = EditorDocument::new("fn main() {}", "rust");
    let plain = EditorDocument::new("fn main() {}", "");
    let ed = showing(&plain);
    let keyword = "color:#569cd6";
    assert!(!styles_under(&ed.root).iter().any(|s| s.contains(keyword)));
    ed.handle.set_document(&rust);
    assert!(
        styles_under(&ed.root).iter().any(|s| s.contains(keyword)),
        "the rust document brings its grammar: `fn` is a keyword"
    );
    assert_eq!(rust.language(), "rust");
}
