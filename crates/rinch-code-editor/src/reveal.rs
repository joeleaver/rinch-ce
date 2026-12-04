//! Scrolling to a place the embedder names: a go-to-line, a jump to a
//! diagnostic, a reveal for a peek — and putting a document back where it was
//! scrolled to when it is shown again (see [`mod@crate::document`]).
//!
//! The caret-following reveal in [`mod@crate::scroll`] is *minimal*: it scrolls
//! just far enough to bring the caret back. That is right when the caret walks
//! off the edge under your own keystrokes, and wrong for a jump, where the
//! target is usually far away and landing it on the viewport's bottom row
//! leaves you no context below it. A jump centres the line instead, and only
//! when it is outside the viewport — Monaco's
//! `revealLineInCenterIfOutsideViewport`, which is also what its go-to-line and
//! "go to problem" use.
//!
//! # A reveal can arrive before the editor has a size
//!
//! An embedder often places the caret right after mounting — open the file,
//! then put the caret on the error's line. Until the first layout the viewport
//! measures 0, and there is no position to compute: centring needs the height,
//! and a scroll offset written now would be clamped by rinch's layout with no
//! `onscroll`, stranding the `scroll_top` mirror (see [`mod@crate::scroll`]).
//! So a reveal that cannot run yet is **parked**, and retried from a timer —
//! the same safe, top-level context the blinker ticks in — until the viewport
//! has been laid out, backing off from a frame to half a second while it
//! stays unlaid-out. Only the latest request is kept: a second reveal, or any
//! caret move by the user, replaces or cancels the parked one, because the
//! user has since gone somewhere else. Unmounting stops the retries.
//!
//! The retry is a poll, and it is one on purpose: rinch fires nothing when an
//! element is first laid out that is safe to scroll from (a bounds-signal
//! subscriber runs inside paint, where a signal write panics — see
//! [`mod@crate::view_state`]). It costs one `client_height` read per tick and
//! only exists while a request is parked, which in practice is the one frame
//! between mount and layout; an editor that is mounted but hidden
//! (`display:none`) keeps its request parked until it is shown, polling at the
//! backed-off rate.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rinch::core::{Memo, NodeHandle, Signal, TimeoutHandle, clear_timeout, set_timeout};
use rinch_code_editor_model::EditorModel;

use crate::render;
use crate::styles::LINE_HEIGHT;

/// How long a parked reveal first waits before trying again, in milliseconds:
/// about a frame, because the usual wait is the one frame between mount and
/// layout.
const RETRY_MS: u32 = 16;

/// The longest a parked reveal waits between tries. Each miss doubles the wait
/// up to this, so an editor kept hidden (`display:none`, a background tab)
/// with a reveal parked costs a measurement twice a second, not sixty times.
const MAX_RETRY_MS: u32 = 500;

/// What a parked request will do once the viewport has a size.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    /// Centre this line if it is outside the viewport; leave the caret alone.
    Line(usize),
    /// Centre the primary caret's line if it is outside the viewport, then
    /// bring its column into view as a keyboard move would.
    Caret,
    /// Scroll to these offsets exactly, clamped into the document: a
    /// document's saved view being put back.
    Offsets { top: f64, left: f64 },
}

/// The scroll offset that centres `line`, or `None` when the line is already
/// entirely inside the viewport. Clamped into the document's scroll range.
pub(crate) fn center_if_outside(
    scroll_top: f32,
    viewport: f32,
    content: f32,
    line: usize,
) -> Option<f32> {
    let top = line as f32 * LINE_HEIGHT;
    let bottom = top + LINE_HEIGHT;
    if top >= scroll_top && bottom <= scroll_top + viewport {
        return None;
    }
    let centred = top + LINE_HEIGHT / 2.0 - viewport / 2.0;
    let max = (content - viewport).max(0.0);
    Some(centred.clamp(0.0, max))
}

/// The view a document arrived with — the offsets a restore asked for — while
/// the viewport has not been put there yet. Until then the live scroll still
/// holds whatever was shown before, so this, not the live scroll, is where
/// the document is: a switch or unmount saves it. A later reveal replacing
/// the parked restore does not clear it, for the same reason.
///
/// It is cleared the moment the viewport is known to be live: anything run
/// against a laid-out viewport, a user action while laid out, and any scroll
/// the user makes — which is why it is shared, `Rc`, with the scroll
/// container's `onscroll` handler, built before the [`Revealer`].
#[derive(Clone, Default)]
pub(crate) struct UnappliedView(Rc<Cell<Option<(f64, f64)>>>);

impl UnappliedView {
    pub(crate) fn get(&self) -> Option<(f64, f64)> {
        self.0.get()
    }

    fn set(&self, top: f64, left: f64) {
        self.0.set(Some((top, left)));
    }

    /// The viewport is live: its own scroll is the document's from now on.
    pub(crate) fn clear(&self) {
        self.0.set(None);
    }
}

/// One editor's embedder-driven reveals. Shared `Rc` between the
/// [`EditorHandle`](crate::EditorHandle) that asks, the input path that
/// cancels, and the timer that retries.
pub(crate) struct Revealer {
    view: NodeHandle,
    /// The viewport's height, `0` until it has been laid out. A closure over
    /// `view.client_height()` in the component; tests stand in a layout.
    measure: Box<dyn Fn() -> f32>,
    model: Rc<RefCell<EditorModel>>,
    scroll_top: Signal<f64>,
    /// The document's scrollable width, for clamping a restored horizontal
    /// offset — rinch's layout clamps only the vertical one.
    content_w: Memo<f32>,
    /// The caret-following reveal, for the horizontal half of a caret jump.
    reveal_caret: Rc<dyn Fn(bool)>,
    pending: Cell<Option<Target>>,
    /// The offsets a restore asked for that the viewport has not been put at
    /// yet. See [`UnappliedView`].
    unapplied: UnappliedView,
    timer: RefCell<Option<TimeoutHandle>>,
    /// Set on unmount, so a parked callback does not re-arm.
    dead: Cell<bool>,
}

impl Revealer {
    pub(crate) fn new(
        view: NodeHandle,
        measure: Box<dyn Fn() -> f32>,
        model: Rc<RefCell<EditorModel>>,
        scroll_top: Signal<f64>,
        content_w: Memo<f32>,
        reveal_caret: Rc<dyn Fn(bool)>,
        unapplied: UnappliedView,
    ) -> Rc<Self> {
        Rc::new(Self {
            view,
            measure,
            model,
            scroll_top,
            content_w,
            reveal_caret,
            pending: Cell::new(None),
            unapplied,
            timer: RefCell::new(None),
            dead: Cell::new(false),
        })
    }

    /// Bring `line` into view, centred if it was outside, without moving the
    /// caret. Parks the request if the viewport has not been laid out yet.
    pub(crate) fn reveal_line(self: &Rc<Self>, line: usize) {
        self.request(Target::Line(line));
    }

    /// Bring the primary caret into view, its line centred if it was outside.
    /// Parks the request if the viewport has not been laid out yet.
    pub(crate) fn reveal_caret(self: &Rc<Self>) {
        self.request(Target::Caret);
    }

    /// Scroll to `top` and `left` exactly — a saved view being put back — each
    /// clamped into the document as it is now. Parks the request if the
    /// viewport has not been laid out yet, like any other reveal, and like any
    /// other it is replaced by a later request or cancelled by the user's next
    /// caret move.
    pub(crate) fn restore(self: &Rc<Self>, top: f64, left: f64) {
        self.request(Target::Offsets { top, left });
    }

    /// [`restore`](Self::restore), but always parked, without trying now:
    /// for a component body, where trying could write a signal from inside
    /// whatever effect is building the component. An editor being built has
    /// no layout yet anyway.
    pub(crate) fn restore_later(self: &Rc<Self>, top: f64, left: f64) {
        self.cancel();
        if self.dead.get() {
            return;
        }
        self.pending.set(Some(Target::Offsets { top, left }));
        self.unapplied.set(top, left);
        self.arm(RETRY_MS);
    }

    /// Forget any parked request: the user has moved since it was made. If
    /// the viewport is laid out, what the user is looking at — not a restore
    /// that never ran — is now where the document is.
    pub(crate) fn cancel(&self) {
        if (self.measure)() > 0.0 {
            self.unapplied.clear();
        }
        self.pending.set(None);
        if let Some(h) = self.timer.borrow_mut().take() {
            clear_timeout(h);
        }
    }

    /// Forget the shown document's view along with any parked request: a
    /// different document is being shown.
    pub(crate) fn clear(&self) {
        self.cancel();
        self.unapplied.clear();
    }

    /// Stop for good, on unmount. What [`unapplied_offsets`] says is kept, so
    /// it still says where the document was meant to be when it is given
    /// back — unmount cleanups run in no order the document's could rely on.
    ///
    /// [`unapplied_offsets`]: Self::unapplied_offsets
    pub(crate) fn stop(&self) {
        self.dead.set(true);
        if let Some(h) = self.timer.borrow_mut().take() {
            clear_timeout(h);
        }
    }

    /// The offsets a [`restore`](Self::restore) asked for, while the viewport
    /// has not been put there yet. Until then these — not the live scroll,
    /// which still holds whatever was shown before — are where the document
    /// is meant to be.
    pub(crate) fn unapplied_offsets(&self) -> Option<(f64, f64)> {
        self.unapplied.get()
    }

    /// The offsets a parked restore will scroll to, if that is what is parked.
    #[cfg(test)]
    pub(crate) fn pending_offsets(&self) -> Option<(f64, f64)> {
        match self.pending.get() {
            Some(Target::Offsets { top, left }) => Some((top, left)),
            _ => None,
        }
    }

    /// Whether a request is parked, waiting for a layout.
    #[cfg(test)]
    pub(crate) fn is_pending(&self) -> bool {
        self.pending.get().is_some()
    }

    fn request(self: &Rc<Self>, target: Target) {
        self.cancel();
        if self.dead.get() {
            return;
        }
        if !self.try_now(target) {
            self.pending.set(Some(target));
            if let Target::Offsets { top, left } = target {
                self.unapplied.set(top, left);
            }
            self.arm(RETRY_MS);
        }
    }

    /// Run `target` if the viewport has a size. Returns whether it ran.
    ///
    /// Call only from an event handler or a timer callback: it writes
    /// `scroll_top`, whose subscribers flush synchronously.
    fn try_now(&self, target: Target) -> bool {
        let viewport = (self.measure)();
        if viewport <= 0.0 {
            return false;
        }
        // Laid out: from here on the live scroll is the document's own.
        self.unapplied.clear();
        if let Target::Offsets { top, left } = target {
            self.scroll_to(viewport, top, left);
            return true;
        }
        let (line, content) = {
            let m = self.model.borrow();
            let line = match target {
                Target::Line(line) => line.min(m.len_lines().saturating_sub(1)),
                Target::Caret => render::caret_line(&m),
                Target::Offsets { .. } => unreachable!("handled above"),
            };
            (line, render::content_height(&m))
        };
        let st = self.scroll_top.get() as f32;
        if let Some(new_st) = center_if_outside(st, viewport, content, line) {
            self.view.set_scroll_top(new_st as f64);
            self.scroll_top.set(new_st as f64);
        }
        if target == Target::Caret {
            // The line is in view now, so the vertical half of this is a no-op
            // and what remains is the column: a jump is keyboard-like, so it
            // gets the padded reveal.
            (self.reveal_caret)(false);
        }
        true
    }

    /// Scroll to exact offsets, clamped: vertically into the range rinch's
    /// layout would clamp to anyway (so the `scroll_top` mirror never strands
    /// at an offset the DOM does not have), horizontally into the document's
    /// width, which nothing else would clamp.
    fn scroll_to(&self, viewport: f32, top: f64, left: f64) {
        let content = render::content_height(&self.model.borrow());
        let top = top.clamp(0.0, (content - viewport).max(0.0) as f64);
        self.view.set_scroll_top(top);
        self.scroll_top.set(top);
        // After the vertical write: `content_w` is folded over the visible
        // line window, which that write has just moved.
        let client_w = self.view.client_width();
        let left = if client_w > 0.0 {
            left.clamp(0.0, (self.content_w.get() as f64 - client_w).max(0.0))
        } else {
            left.max(0.0)
        };
        self.view.set_scroll_left(left);
    }

    fn arm(self: &Rc<Self>, delay: u32) {
        let this = Rc::clone(self);
        let handle = set_timeout(delay, move || {
            this.timer.borrow_mut().take();
            if this.dead.get() {
                return;
            }
            let Some(target) = this.pending.get() else {
                return;
            };
            if this.try_now(target) {
                this.pending.set(None);
            } else {
                this.arm((delay * 2).min(MAX_RETRY_MS));
            }
        });
        *self.timer.borrow_mut() = Some(handle);
    }
}

#[cfg(test)]
#[path = "reveal_tests.rs"]
mod revealer_tests;

#[cfg(test)]
mod tests {
    use super::center_if_outside;
    use crate::styles::LINE_HEIGHT;

    // A 200px viewport over a 100-line (2000px) document.
    const VIEWPORT: f32 = 200.0;
    const CONTENT: f32 = 100.0 * LINE_HEIGHT;

    #[test]
    fn a_line_already_in_view_does_not_scroll() {
        assert_eq!(center_if_outside(0.0, VIEWPORT, CONTENT, 0), None);
        assert_eq!(center_if_outside(0.0, VIEWPORT, CONTENT, 9), None);
        assert_eq!(center_if_outside(400.0, VIEWPORT, CONTENT, 25), None);
    }

    #[test]
    fn a_line_partly_out_of_view_counts_as_outside() {
        // Line 10 starts exactly at the bottom edge of a viewport at 0.
        assert!(center_if_outside(0.0, VIEWPORT, CONTENT, 10).is_some());
        // Line 19 straddles the top edge of a viewport at 390.
        assert!(center_if_outside(390.0, VIEWPORT, CONTENT, 19).is_some());
    }

    #[test]
    fn a_line_below_the_viewport_lands_in_its_middle() {
        // Line 50's box is 1000..1020; its middle at 1010 sits at viewport
        // middle (100px down) when the offset is 910.
        assert_eq!(center_if_outside(0.0, VIEWPORT, CONTENT, 50), Some(910.0));
    }

    #[test]
    fn a_line_above_the_viewport_lands_in_its_middle() {
        assert_eq!(
            center_if_outside(1500.0, VIEWPORT, CONTENT, 50),
            Some(910.0)
        );
    }

    #[test]
    fn centring_is_clamped_into_the_document() {
        // Near the top there is nothing above to centre against.
        assert_eq!(center_if_outside(1500.0, VIEWPORT, CONTENT, 2), Some(0.0));
        // Near the bottom the offset stops at the last full page.
        assert_eq!(
            center_if_outside(0.0, VIEWPORT, CONTENT, 99),
            Some(CONTENT - VIEWPORT)
        );
    }

    #[test]
    fn a_document_shorter_than_the_viewport_never_scrolls_past_zero() {
        // Everything fits, so every line is in view.
        assert_eq!(center_if_outside(0.0, VIEWPORT, 5.0 * LINE_HEIGHT, 4), None);
    }
}
