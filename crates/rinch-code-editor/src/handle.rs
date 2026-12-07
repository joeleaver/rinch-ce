//! A handle onto a mounted editor — how an embedder reaches in.
//!
//! By default the editor owns its document. That is the right default: nearly
//! every embedder wants a text box, not a document to administer. (One that
//! shows several files in one editor owns them instead, as
//! [`EditorDocument`]s — see [`mod@crate::document`].) But an embedder
//! does need to reach in now and then — to put the caret on the line a
//! compiler error names, to read the text back, or, for a collaborative
//! session, to replay a peer's edits and collect this editor's own for
//! publication — and rinch gives a component no way to hand anything back to
//! its parent (there is no `ref:` prop, and a component body's return value is
//! a DOM node).
//!
//! So the parent brings the container and the editor fills it in: construct an
//! [`EditorHandle`], pass it as the `handle` prop, and it is attached by the
//! time the first event fires. This is the same shape as the reference
//! bindings, which take an already-constructed editor object —
//! `new MonacoBinding(ytext, model, editors, awareness)` in y-monaco — rather
//! than constructing one.
//!
//! # Two kinds of handle
//!
//! [`EditorHandle`] gives the controls every embedder can use — the caret,
//! reveals, focus, the text. [`CollaborativeHandle`] gives those too (it
//! dereferences to its editor handle) and adds the two calls a collaborative
//! session pumps through: [`take_local_changes`](CollaborativeHandle::take_local_changes)
//! and [`apply_remote`](CollaborativeHandle::apply_remote). Only an editor
//! mounted with a collaborative handle records its local changes. They are two
//! types rather than a flag so that the choice cannot be got wrong quietly: a
//! queue that nobody drains would grow with every keystroke of an editor that
//! only wanted go-to-line, and replaying remote edits into an editor that is
//! not recording is a divergence the model asserts on — with two types, the
//! first cannot happen and the second does not compile.
//!
//! # The order that is not optional
//!
//! Local changes must reach the shared document **before** any remote edit is
//! replayed. A peer's splices were computed against a document that has already
//! absorbed your keystrokes; applying them to a buffer holding edits the
//! document has never seen puts every offset in the batch somewhere else. So a
//! pump tick is always: [`take_local_changes`](CollaborativeHandle::take_local_changes)
//! → publish → receive → [`apply_remote`](CollaborativeHandle::apply_remote). Getting
//! it backwards is not a subtle degradation, and the model asserts on it in
//! release builds rather than diverging quietly.
//!
//! # Why nothing here echoes
//!
//! An edit replayed through [`apply_remote`](CollaborativeHandle::apply_remote) is
//! never recorded as a local change (`EditorModel::apply_edit` does not record
//! — recording happens only on the local edit path), so it cannot come back
//! round and be republished. y-monaco and y-codemirror.next both need an
//! explicit origin tag on the transaction to get this right; here the two paths
//! into the buffer are simply different functions, and only one of them records.

use std::cell::RefCell;
use std::rc::Rc;

use rinch_code_editor_model::{Change, Position, Selection, Splice};

use crate::document::{EditorDocument, Showing};
use crate::input::InputCtx;
use crate::reveal::Revealer;

/// A live connection to one mounted [`CodeEditor`](crate::CodeEditor).
///
/// Construct one, pass it as the `handle` prop, keep your copy. Cloning is
/// cheap and every clone refers to the same editor. Until the component has
/// mounted, and after it unmounts, every method is a safe no-op — see
/// [`is_attached`](Self::is_attached).
///
/// Every method that moves something — the caret, the scroll, the keyboard,
/// the document — writes a signal, and a rinch signal write flushes its
/// subscribers synchronously. Call them from an event handler or a timer
/// callback, never from inside a running effect, which a flush would re-enter
/// and panic.
#[derive(Clone, Default)]
pub struct EditorHandle {
    attached: Rc<RefCell<Option<Attached>>>,
    /// Whether attaching turns on local-change recording.
    collaborative: bool,
}

#[derive(Clone)]
struct Attached {
    ctx: InputCtx,
    revealer: Rc<Revealer>,
    showing: Rc<Showing>,
}

impl std::fmt::Debug for EditorHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditorHandle")
            .field(
                "state",
                &if self.is_attached() {
                    "attached"
                } else {
                    "detached"
                },
            )
            .field("collaborative", &self.collaborative)
            .finish()
    }
}

impl EditorHandle {
    /// A handle for driving the editor from outside: the caret, reveals,
    /// focus, the text. The editor records nothing for publication; for a
    /// collaborative session use [`CollaborativeHandle`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the editor this belongs to is currently mounted.
    ///
    /// Worth checking before a pump tick does real work: a handle whose editor
    /// has gone away answers every question with "nothing", which is
    /// indistinguishable from an idle editor.
    pub fn is_attached(&self) -> bool {
        self.attached.borrow().is_some()
    }

    /// The document's full text.
    pub fn text(&self) -> String {
        self.snapshot()
            .map(|a| a.ctx.model.borrow().text())
            .unwrap_or_default()
    }

    // ---- the document ----------------------------------------------------

    /// The document the editor is showing: the one passed as the `document`
    /// prop or to [`set_document`](Self::set_document), or the one the editor
    /// made from its `text` and `language` props. `None` while unmounted.
    pub fn document(&self) -> Option<EditorDocument> {
        self.snapshot().map(|a| a.showing.current())
    }

    /// Show `document` in place of the current one — switching tabs. The
    /// current document keeps its text, undo history, selections and scroll
    /// position, and gets them all back when it is shown again; `document`
    /// comes back exactly as it was last left, its scroll put back once the
    /// editor has a layout. The editor's `read_only` and `theme` apply to
    /// whichever document it shows. A no-op if `document` is already the one
    /// shown, or if the editor is not mounted.
    ///
    /// Like a caret move it fires `on_change`; it does not take or give up
    /// the keyboard. A drag in progress stops following the pointer, and a
    /// reveal still waiting for the first layout is dropped, since both were
    /// about the other document.
    ///
    /// Call it from an event handler or a timer — a tab's `onclick` — not
    /// from an effect: it writes the editor's signals, and a signal written
    /// inside an effect panics. A tab bar driven by a "selected tab" signal
    /// switches in the handler that sets the signal, not in an effect that
    /// watches it.
    ///
    /// # Panics
    ///
    /// If `document` is shown by another editor (a document is shown by one
    /// editor at a time), or if this is a [`CollaborativeHandle`]'s editor: a
    /// collaborative session is bound to one shared document, and its local
    /// changes and remote replays would otherwise land in whichever file
    /// happened to be on screen. Mount one editor per shared document instead.
    pub fn set_document(&self, document: &EditorDocument) {
        assert!(
            !self.collaborative,
            "rinch-code-editor: a collaborative editor cannot switch documents; \
             mount one editor per shared document"
        );
        if let Some(a) = self.snapshot() {
            a.showing.switch(document);
        }
    }

    // ---- the caret, the scroll, the keyboard ----------------------------

    /// Collapse the selection to one caret at char `offset` (clamped into the
    /// document) and bring it into view, the way a jump to a diagnostic does:
    /// its line is centred if it was outside the viewport, and left alone if
    /// it was already on screen.
    ///
    /// This is a local caret move like any other: the caret's blink restarts
    /// and `on_change` fires, so a collaborative embedder republishes it. It
    /// does not take the keyboard — call [`focus`](Self::focus) as well when
    /// the user should be able to type there straight away, as Monaco's
    /// `setPosition` leaves focus to `editor.focus()`.
    ///
    /// Fine to call from the handler that mounted the editor: a reveal asked
    /// for before the editor has been laid out is held until it has. (Not from
    /// the mounting component's body, which may be running inside an effect.)
    pub fn set_cursor(&self, offset: usize) {
        self.place(|m| m.len_chars().min(offset));
    }

    /// [`set_cursor`](Self::set_cursor) by line and column, both zero-based,
    /// the column counted in chars (a tab is one). Each is clamped: a line
    /// past the end lands at the end of the document, a column past the end
    /// of its line at the end of that line. A compiler's one-based "line 12"
    /// is `set_cursor_at(11, 0)`.
    pub fn set_cursor_at(&self, line: usize, column: usize) {
        self.place(|m| m.buffer().offset_of(Position::new(line, column)));
    }

    /// Bring `line` (zero-based, clamped) into view without moving the caret —
    /// for a peek or a preview. Centred if it was outside the viewport.
    pub fn reveal_line(&self, line: usize) {
        if let Some(a) = self.snapshot() {
            a.revealer.reveal_line(line);
        }
    }

    /// Give this editor the keyboard, taking it from any other editor, as a
    /// click into it does.
    pub fn focus(&self) {
        if let Some(a) = self.snapshot() {
            a.ctx.take_focus();
            (a.ctx.blink_restart)();
        }
    }

    /// Where the primary selection is, focused or not — for remembering where
    /// the reader was. (For presence use [`selection`](Self::selection), which
    /// is `None` while unfocused.)
    pub fn primary_selection(&self) -> Option<Selection> {
        let a = self.snapshot()?;
        let m = a.ctx.model.borrow();
        Some(*m.selections().primary())
    }

    fn place(&self, offset_in: impl FnOnce(&rinch_code_editor_model::EditorModel) -> usize) {
        let Some(a) = self.snapshot() else {
            return;
        };
        // Confine the borrow: the version bump below flushes render effects,
        // and they read the model.
        let uncap = {
            let mut m = a.ctx.model.borrow_mut();
            let offset = offset_in(&m);
            m.set_cursor(offset);
            // A caret past a long line's rendering cap lifts the cap, as a
            // click there does — otherwise it would sit on text nobody drew.
            let cap = a.ctx.stop_after.get();
            cap != usize::MAX && m.buffer().position_of(offset).col >= cap
        };
        if uncap {
            a.ctx.stop_after.set(usize::MAX);
        }
        a.ctx.bump();
        a.revealer.reveal_caret();
        (a.ctx.blink_restart)();
    }

    // ---- presence --------------------------------------------------------

    /// Where this editor's caret is, for publishing as presence — or `None`
    /// when it does not have one worth publishing.
    ///
    /// `None` means the editor is unmounted or unfocused, and unfocused is the
    /// interesting case: it is how "I am still here but I am not editing this"
    /// is expressed, and republishing it is what removes your caret from
    /// everyone else's screen. The editor reports a focus change through
    /// `on_change` precisely so this gets re-read.
    ///
    /// The *primary* selection only. Presence carries one caret per person —
    /// Yjs's awareness shape, which the whole ecosystem reads — so a
    /// multi-cursor local selection publishes its primary, as y-codemirror.next
    /// publishes CodeMirror's main range.
    pub fn selection(&self) -> Option<Selection> {
        let a = self.snapshot()?;
        if !a.ctx.focused.get() {
            return None;
        }
        let model = a.ctx.model.borrow();
        Some(*model.selections().primary())
    }

    // ---- the component's side ------------------------------------------

    /// Whether a reveal is parked waiting for the first layout.
    #[cfg(test)]
    pub(crate) fn reveal_pending(&self) -> bool {
        self.snapshot().is_some_and(|a| a.revealer.is_pending())
    }

    /// The offsets a parked restore will scroll to, if one is parked.
    #[cfg(test)]
    pub(crate) fn pending_restore(&self) -> Option<(f64, f64)> {
        self.snapshot().and_then(|a| a.revealer.pending_offsets())
    }

    /// Whether the attached editor's model holds local changes not yet taken.
    #[cfg(test)]
    pub(crate) fn has_local_changes(&self) -> Option<bool> {
        self.snapshot()
            .map(|a| a.ctx.model.borrow().has_local_changes())
    }

    /// The editor's `scroll_top` mirror, for a test to stand in a scroll.
    #[cfg(test)]
    pub(crate) fn scroll_top_signal(&self) -> Option<rinch::core::Signal<f64>> {
        self.snapshot().map(|a| a.ctx.scroll_top)
    }

    /// The editor's find widget controller.
    #[cfg(test)]
    pub(crate) fn find_ctx(&self) -> Option<InputCtx> {
        self.snapshot().map(|a| a.ctx)
    }

    /// The live long-line rendering cap.
    #[cfg(test)]
    pub(crate) fn render_cap(&self) -> Option<usize> {
        self.snapshot().map(|a| a.ctx.stop_after.get())
    }

    /// Whether this is a [`CollaborativeHandle`]'s editor handle, whose
    /// editor records its local changes for publication.
    pub(crate) fn is_collaborative(&self) -> bool {
        self.collaborative
    }

    /// Called once by the component, at mount.
    pub(crate) fn attach(&self, ctx: InputCtx, revealer: Rc<Revealer>, showing: Rc<Showing>) {
        *self.attached.borrow_mut() = Some(Attached {
            ctx,
            revealer,
            showing,
        });
    }

    /// Called by the component's cleanup. Drops the editor's model, so a handle
    /// an application forgot to release cannot keep a whole document alive.
    pub(crate) fn detach(&self) {
        *self.attached.borrow_mut() = None;
    }

    /// The attached parts, copied out so the outer `RefCell` is not still
    /// borrowed while signals are written and effects run.
    fn snapshot(&self) -> Option<Attached> {
        self.attached.borrow().clone()
    }
}

/// The handle for a collaborative session: an [`EditorHandle`] whose editor
/// records every local change for [`take_local_changes`](Self::take_local_changes),
/// from the moment it mounts, and accepts a collaborator's edits through
/// [`apply_remote`](Self::apply_remote).
///
/// Pass [`editor`](Self::editor) as the `handle` prop. Every [`EditorHandle`]
/// control is available on this too, through `Deref`. Drain the local changes
/// on every pump tick, or they accumulate.
#[derive(Clone)]
pub struct CollaborativeHandle {
    editor: EditorHandle,
}

impl Default for CollaborativeHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for CollaborativeHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("CollaborativeHandle")
            .field(&self.editor)
            .finish()
    }
}

impl std::ops::Deref for CollaborativeHandle {
    type Target = EditorHandle;

    fn deref(&self) -> &EditorHandle {
        &self.editor
    }
}

impl CollaborativeHandle {
    /// A handle whose editor will record its local changes once mounted.
    pub fn new() -> Self {
        Self {
            editor: EditorHandle {
                attached: Rc::default(),
                collaborative: true,
            },
        }
    }

    /// The editor handle to pass as the `handle` prop. It refers to the same
    /// editor as this one, and keeps it recording.
    pub fn editor(&self) -> EditorHandle {
        self.editor.clone()
    }

    /// Take every local change recorded since the last call, oldest first, and
    /// hand them to the shared document in that order.
    ///
    /// Includes undo and redo, deliberately: to a shared document, reverting is
    /// not a rewind but another edit, and one that goes unpublished silently
    /// splits the session in two.
    pub fn take_local_changes(&self) -> Vec<Change> {
        self.editor
            .snapshot()
            .map(|a| a.ctx.model.borrow_mut().take_local_changes())
            .unwrap_or_default()
    }

    /// Replay a collaborator's edits and repaint. Returns whether anything
    /// actually changed.
    ///
    /// Deliberately does **not** scroll: a remote edit is not a reason to move
    /// this reader's viewport, and the caret-reveal that follows local input is
    /// skipped here for exactly that reason.
    pub fn apply_remote(&self, splices: &[Splice]) -> bool {
        let Some(a) = self.editor.snapshot() else {
            return false;
        };
        // Confine the borrow: the version bump flushes render effects, and they
        // read the model.
        let changed = {
            let mut model = a.ctx.model.borrow_mut();
            model.apply_remote(splices).is_some()
        };
        if changed {
            a.ctx.version.update(|v| *v = v.wrapping_add(1));
        }
        changed
    }
}
