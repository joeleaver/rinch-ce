//! Documents the embedder owns, so one mounted editor can show several files.
//!
//! An editor with tabs is one [`CodeEditor`](crate::CodeEditor) and several
//! open files. Each file needs to keep, while it is not on screen, everything
//! the user would notice losing: its text, its undo history, its selections,
//! its language, and where it was scrolled to. That is Monaco's split between
//! `ITextModel` and the editor (`editor.setModel`, with the view state saved
//! and restored per model), and it is the split here: an [`EditorDocument`] is
//! the file, the editor is the view, and
//! [`EditorHandle::set_document`](crate::EditorHandle::set_document) changes
//! which file the view shows.
//!
//! # How a switch works
//!
//! The editor's parts — the keyboard path, the mouse, the render, the reveals
//! — all hold one shared cell with the document in it. A switch moves the
//! outgoing document's contents out of that cell and the incoming one's in,
//! rather than handing every part a different cell, so none of them can be
//! left holding the old file. A document is therefore always in exactly one
//! place: *parked* (holding its own contents, plus the view state it was left
//! with) or *shown* (its contents in one editor's cell). Which is why a
//! document can be shown by one editor at a time.
//!
//! An editor mounted without a document — just the `text` and `language`
//! props — makes one of its own from them, so
//! [`EditorHandle::document`](crate::EditorHandle::document) always has an
//! answer and switching away from that first file loses nothing either.
//!
//! What belongs to the view rather than the file is reset by a switch: a
//! reveal still waiting for a layout, a mouse drag in progress, the
//! double-click count. And what the editor imposes on whatever it shows — its
//! `read_only` and `theme` props — is applied to the incoming document.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rinch::core::{Effect, Signal, untracked};
use rinch_code_editor_model::{EditorModel, PlainHighlighter};

use crate::highlight;
use crate::input::InputCtx;
use crate::mouse::ClickCounter;
use crate::reveal::Revealer;
use crate::styles::STOP_RENDERING_LINE_AFTER;
use crate::theme::{self, EditorTheme};

/// One open file: its text, undo history, selections and language, and where
/// it was scrolled to the last time an editor showed it.
///
/// Create one per file, show it with
/// [`EditorHandle::set_document`](crate::EditorHandle::set_document) or the
/// `document` prop, and keep it for as long as the file is open: everything
/// the user did to the file stays in it while another one is on screen.
/// Cloning is cheap and every clone is the same document; `==` asks exactly
/// that.
///
/// A document is shown by at most one editor at a time.
#[derive(Clone)]
pub struct EditorDocument {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    language: String,
    place: Place,
}

enum Place {
    /// In no editor: the document holds its own contents.
    Parked {
        model: Box<EditorModel>,
        view: SavedView,
    },
    /// In an editor: the contents are in that editor's cell.
    Shown { cell: Rc<RefCell<EditorModel>> },
}

/// The part of a document's state that belongs to how it was being viewed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SavedView {
    scroll_top: f64,
    scroll_left: f64,
    /// Monaco's `stopRenderingLineAfter`, which a click past a long line's cap
    /// lifts for good. Per document: lifting it was about that file's lines.
    pub(crate) stop_after: usize,
}

impl SavedView {
    const FRESH: Self = Self {
        scroll_top: 0.0,
        scroll_left: 0.0,
        stop_after: STOP_RENDERING_LINE_AFTER,
    };
}

impl PartialEq for EditorDocument {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl std::fmt::Debug for EditorDocument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.inner.borrow();
        f.debug_struct("EditorDocument")
            .field("language", &inner.language)
            .field("shown", &matches!(inner.place, Place::Shown { .. }))
            .finish()
    }
}

impl EditorDocument {
    /// A document holding `text`, highlighted as `language` (a bundled
    /// grammar's name, e.g. `"rust"`; empty, or a grammar not compiled in, is
    /// plain text — the same rule as the editor's `language` prop). Its caret
    /// starts at the beginning and its undo history is empty.
    pub fn new(text: &str, language: &str) -> Self {
        // The token colours are a placeholder: whichever editor shows the
        // document re-themes it from its own `theme` prop first.
        let highlighter = highlight::make_highlighter(language, theme::dark_tokens());
        let model = EditorModel::from_text(text, highlighter);
        Self::parked(model, language)
    }

    pub(crate) fn parked(model: EditorModel, language: &str) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                language: language.to_owned(),
                place: Place::Parked {
                    model: Box::new(model),
                    view: SavedView::FRESH,
                },
            })),
        }
    }

    /// The document's full text, whether or not an editor is showing it.
    pub fn text(&self) -> String {
        self.with_model(EditorModel::text)
    }

    /// The language it was created with.
    pub fn language(&self) -> String {
        self.inner.borrow().language.clone()
    }

    /// Whether an editor is showing it.
    pub fn is_shown(&self) -> bool {
        matches!(self.inner.borrow().place, Place::Shown { .. })
    }

    /// Whether there is anything to undo.
    pub fn can_undo(&self) -> bool {
        self.with_model(EditorModel::can_undo)
    }

    /// Whether there is anything to redo.
    pub fn can_redo(&self) -> bool {
        self.with_model(EditorModel::can_redo)
    }

    /// The colour its highlighter gives `scope`, for a test to see which
    /// theme it carries.
    #[cfg(test)]
    pub(crate) fn token_colour(&self, scope: &str) -> Option<rinch_code_editor_model::Rgba> {
        self.with_model(|m| {
            let theme = m.theme();
            theme.color(theme.resolve(scope).foreground())
        })
    }

    /// The scroll offset it was left at, while parked.
    #[cfg(test)]
    pub(crate) fn saved_scroll_top(&self) -> Option<f64> {
        match &self.inner.borrow().place {
            Place::Parked { view, .. } => Some(view.scroll_top),
            _ => None,
        }
    }

    fn with_model<R>(&self, f: impl FnOnce(&EditorModel) -> R) -> R {
        match &self.inner.borrow().place {
            Place::Parked { model, .. } => f(model),
            Place::Shown { cell } => f(&cell.borrow()),
        }
    }

    /// Take the contents out to be shown in the editor whose cell is `cell`,
    /// leaving the document marked as shown there. Returns the contents and
    /// the view to restore.
    ///
    /// # Panics
    ///
    /// If it is shown already — before changing anything.
    fn unpark(&self, cell: &Rc<RefCell<EditorModel>>) -> (EditorModel, SavedView) {
        self.assert_parked();
        let mut inner = self.inner.borrow_mut();
        match std::mem::replace(&mut inner.place, Place::Shown { cell: cell.clone() }) {
            Place::Parked { model, view } => (*model, view),
            Place::Shown { .. } => unreachable!("checked above"),
        }
    }

    fn assert_parked(&self) {
        match self.inner.borrow().place {
            Place::Parked { .. } => {}
            Place::Shown { .. } => panic!(
                "rinch-code-editor: this EditorDocument is already shown by another \
                 editor; a document is shown by one editor at a time — show a \
                 different document there first"
            ),
        }
    }

    /// Give the document its contents back, with the view it is being left at.
    fn park(&self, model: EditorModel, view: SavedView) {
        self.inner.borrow_mut().place = Place::Parked {
            model: Box::new(model),
            view,
        };
    }
}

/// One mounted editor's side of documents: which one it is showing, and how to
/// show another. Shared between the handle that asks and the unmount cleanup.
pub(crate) struct Showing {
    ctx: InputCtx,
    revealer: Rc<Revealer>,
    current: RefCell<EditorDocument>,
    read_only: Signal<bool>,
    theme: Signal<EditorTheme>,
    /// Bumped on every switch, so a mouse drag that began in the previous
    /// document can tell and stop (see [`mod@crate::mouse`]).
    epoch: Rc<Cell<u64>>,
}

impl Showing {
    /// The second half of mounting, once the editor's input context exists:
    /// `document` was put in the cell by [`mount`], which returned `view`.
    /// Its scroll is restored once the editor has a layout.
    ///
    /// Called from the component body, so it writes no signal: the restore is
    /// parked for a timer to carry out.
    pub(crate) fn new(
        ctx: InputCtx,
        revealer: Rc<Revealer>,
        document: EditorDocument,
        view: SavedView,
        read_only: Signal<bool>,
        theme: Signal<EditorTheme>,
    ) -> Rc<Self> {
        if view.scroll_top > 0.0 || view.scroll_left > 0.0 {
            revealer.restore_later(view.scroll_top, view.scroll_left);
        }
        let epoch = ctx.doc_epoch.clone();
        Rc::new(Self {
            ctx,
            revealer,
            current: RefCell::new(document),
            read_only,
            theme,
            epoch,
        })
    }

    pub(crate) fn current(&self) -> EditorDocument {
        self.current.borrow().clone()
    }

    /// Show `next` instead of the current document. A no-op if it is already
    /// the one shown here. From an event handler or a timer only: it writes
    /// signals.
    ///
    /// # Panics
    ///
    /// If `next` is shown by another editor.
    pub(crate) fn switch(&self, next: &EditorDocument) {
        if *self.current.borrow() == *next {
            return;
        }
        // Refuse before touching anything, so a failed switch leaves this
        // editor exactly as it was.
        next.assert_parked();
        let ctx = &self.ctx;

        // Where the outgoing document is left — read before the revealer is
        // cleared, because a restore it has not carried out yet is where the
        // document is meant to be.
        let leaving = self.view_now();

        // What belonged to the view of the outgoing document.
        self.epoch.set(self.epoch.get().wrapping_add(1));
        self.revealer.clear();
        ctx.stop_drag_scroll();
        *ctx.gesture.borrow_mut() = None;
        *ctx.clicks.borrow_mut() = ClickCounter::new();

        // Move the contents: incoming into the cell, outgoing back into its
        // document.
        let (mut incoming, view) = next.unpark(&ctx.model);
        untracked(|| prepare(&mut incoming, self.read_only, self.theme));
        let mut outgoing = std::mem::replace(&mut *ctx.model.borrow_mut(), incoming);
        // Typing after coming back starts a new undo step.
        outgoing.push_undo_stop();
        let previous = self.current.replace(next.clone());
        previous.park(outgoing, leaving);
        // What the find widget found was found in the outgoing document. Only
        // now, with the incoming one in the cell, or the repaint this sets off
        // would search the outgoing one again.
        ctx.find.document_switched();

        // Repaint with the incoming document, then put its view back. Every
        // write here flushes the render, which reads the cell — already the
        // incoming document's, so no frame mixes the two.
        ctx.stop_after.set(view.stop_after);
        ctx.bump();
        if view.scroll_top > 0.0 || view.scroll_left > 0.0 || self.scrolled() {
            self.revealer.restore(view.scroll_top, view.scroll_left);
        }
        (ctx.blink_restart)();
    }

    /// On unmount: give the shown document its contents back, so it can be
    /// shown again — here after a remount, or by another editor.
    ///
    /// Typing after it is shown again starts a new undo step, as after a
    /// switch. Local changes a collaborative editor recorded and has not yet
    /// published stay queued in the document: the editor that shows it next
    /// decides whether they are collected ([`mount`]).
    pub(crate) fn unmount(&self) {
        let view = self.view_now();
        let mut model = std::mem::replace(&mut *self.ctx.model.borrow_mut(), placeholder());
        model.push_undo_stop();
        self.current.borrow().park(model, view);
    }

    /// Where the shown document is now. A restore the revealer has not
    /// carried out yet wins over the live scroll: until a layout lets it run,
    /// the viewport still holds the previous document's offset (or none at
    /// all).
    fn view_now(&self) -> SavedView {
        let ctx = &self.ctx;
        let (scroll_top, scroll_left) = self
            .revealer
            .unapplied_offsets()
            .unwrap_or_else(|| (untracked(|| ctx.scroll_top.get()), ctx.view.scroll_left()));
        SavedView {
            scroll_top,
            scroll_left,
            stop_after: untracked(|| ctx.stop_after.get()),
        }
    }

    /// Whether the viewport is scrolled away from the origin on either axis.
    fn scrolled(&self) -> bool {
        untracked(|| self.ctx.scroll_top.get()) > 0.0 || self.ctx.view.scroll_left() > 0.0
    }
}

/// The first half of mounting: the new editor's cell, holding `document`'s
/// contents, and the view it was left with (for [`Showing::new`] and the
/// editor's `stop_after` signal). From here on, every document the cell holds
/// follows the editor's `read_only` and `theme` props.
///
/// The cell is what every part of the editor reads the shown document
/// through: `RefCell` because the keyboard interceptor and the render effects
/// both reach it, `Rc` because they outlive the component body.
///
/// # Panics
///
/// If `document` is shown by another editor.
pub(crate) fn mount(
    document: &EditorDocument,
    collaborative: bool,
    read_only: Signal<bool>,
    theme: Signal<EditorTheme>,
) -> (Rc<RefCell<EditorModel>>, SavedView) {
    let cell = Rc::new(RefCell::new(placeholder()));
    let (mut model, view) = document.unpark(&cell);
    // A collaborative editor queues every local edit for publication; turning
    // that on keeps whatever an earlier mount of the same document queued and
    // has not published yet. Any other editor has nobody to collect the
    // queue, so it stops recording and drops what is queued — which only a
    // collaborative editor that has since gone could have left.
    model.record_local_changes(collaborative);
    *cell.borrow_mut() = model;

    // Keep the shown document's read-only flag on the prop. The model is
    // where the refusal lives, so every edit path — keyboard, clipboard,
    // history — is covered by one check rather than one per key binding. This
    // effect writes no signal, only the model, so it is safe to run from
    // wherever the embedder flips `read_only`; it runs once now for the
    // initial value. A switch applies the prop to the incoming document
    // itself ([`prepare`]); this keeps it applied as the prop changes.
    Effect::new({
        let cell = cell.clone();
        move || {
            let on = read_only.get();
            cell.borrow_mut().set_read_only(on);
        }
    });

    // Keep the highlighter on the theme prop's token colours (a document
    // arrives coloured with placeholder tokens; this re-themes it). Like the
    // read-only effect it writes no signal, only the model; the text rows read
    // `theme` too, and are registered after this, so rinch (which runs effects
    // in registration order) re-themes the model before they re-read the
    // tokens. The chrome needs nothing here: it is CSS custom properties on
    // the root, whose style reads the theme directly.
    Effect::new({
        let cell = cell.clone();
        move || {
            let tokens = theme.with(|t| t.tokens.clone());
            cell.borrow_mut().set_theme(tokens);
        }
    });

    (cell, view)
}

/// Make a document's contents follow the editor about to show them. Only a
/// non-collaborative editor switches documents, so the incoming document
/// records no local changes there, as [`mount`] would have it.
fn prepare(model: &mut EditorModel, read_only: Signal<bool>, theme: Signal<EditorTheme>) {
    model.record_local_changes(false);
    model.set_read_only(read_only.get());
    model.set_theme(theme.with(|t| t.tokens.clone()));
}

/// What fills an editor's cell while it is being built, and after unmount
/// once its document has been given back. Never drawn.
pub(crate) fn placeholder() -> EditorModel {
    EditorModel::new(Box::new(PlainHighlighter::new(theme::dark_tokens())))
}

#[cfg(test)]
#[path = "document_tests.rs"]
mod tests;
