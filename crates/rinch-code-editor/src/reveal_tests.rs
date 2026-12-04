//! The revealer against a stand-in layout: a viewport whose height the test
//! sets, and rinch's virtual clock for the retry timer.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use rinch::core::{Memo, NodeHandle, NodeId, Signal};
use rinch_code_editor_model::{EditorModel, PlainHighlighter};
use rinch_core::dom::mock::MockDomDocument;
use rinch_core::timer::{fire_timeout, virtual_time};

use super::{MAX_RETRY_MS, RETRY_MS, Revealer, UnappliedView};
use crate::styles::LINE_HEIGHT;
use crate::theme::dark_tokens as dark_theme;

/// A 200px viewport over a 100-line document, not yet laid out.
struct Rig {
    revealer: Rc<Revealer>,
    model: Rc<RefCell<EditorModel>>,
    scroll_top: Signal<f64>,
    viewport: Rc<Cell<f32>>,
    /// Every call of the caret-following reveal, by its `minimal` flag.
    caret_reveals: Rc<RefCell<Vec<bool>>>,
}

impl Rig {
    fn new() -> Self {
        virtual_time::install();
        let text = vec!["line"; 100].join("\n");
        let model = Rc::new(RefCell::new(EditorModel::from_text(
            &text,
            Box::new(PlainHighlighter::new(dark_theme())),
        )));
        let scroll_top = Signal::new(0.0_f64);
        let viewport = Rc::new(Cell::new(0.0_f32));
        let caret_reveals = Rc::new(RefCell::new(Vec::new()));
        let detached: Weak<RefCell<MockDomDocument>> = Weak::new();
        let revealer = Revealer::new(
            NodeHandle::new(NodeId(0), detached),
            Box::new({
                let viewport = viewport.clone();
                move || viewport.get()
            }),
            model.clone(),
            scroll_top,
            Memo::new(|| 0.0),
            Rc::new({
                let calls = caret_reveals.clone();
                move |minimal| calls.borrow_mut().push(minimal)
            }),
            UnappliedView::default(),
        );
        Self {
            revealer,
            model,
            scroll_top,
            viewport,
            caret_reveals,
        }
    }

    fn lay_out(&self) {
        self.viewport.set(200.0);
    }

    /// Let `ms` of virtual time pass, firing every timer that falls due.
    fn advance(&self, ms: u64) {
        let until = virtual_time::elapsed().expect("installed") + Duration::from_millis(ms);
        let mut fired = 0;
        while let Some(id) = virtual_time::take_due(until, u64::MAX) {
            fired += 1;
            assert!(fired < 10_000, "a timer re-arms with no delay");
            fire_timeout(id);
        }
        virtual_time::advance_to(until);
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.revealer.stop();
        virtual_time::uninstall();
    }
}

#[test]
fn a_laid_out_editor_centres_an_off_screen_line_at_once() {
    let rig = Rig::new();
    rig.lay_out();
    rig.revealer.reveal_line(50);
    assert_eq!(rig.scroll_top.get(), 910.0);
    assert!(!rig.revealer.is_pending());
    assert_eq!(
        rig.model.borrow().selections().primary().head,
        0,
        "revealing a line leaves the caret alone"
    );
    assert!(rig.caret_reveals.borrow().is_empty());
}

#[test]
fn a_line_already_on_screen_does_not_scroll() {
    let rig = Rig::new();
    rig.lay_out();
    rig.revealer.reveal_line(5);
    assert_eq!(rig.scroll_top.get(), 0.0);
}

#[test]
fn a_line_past_the_end_reveals_the_last_line() {
    let rig = Rig::new();
    rig.lay_out();
    rig.revealer.reveal_line(10_000);
    assert_eq!(rig.scroll_top.get(), f64::from(100.0 * LINE_HEIGHT - 200.0));
}

#[test]
fn a_reveal_before_layout_waits_for_it() {
    let rig = Rig::new();
    rig.revealer.reveal_line(50);
    assert!(rig.revealer.is_pending());
    assert_eq!(rig.scroll_top.get(), 0.0, "nothing to centre against yet");

    rig.advance(u64::from(RETRY_MS) * 3);
    assert!(rig.revealer.is_pending(), "still no layout, still waiting");

    rig.lay_out();
    rig.advance(u64::from(MAX_RETRY_MS));
    assert!(!rig.revealer.is_pending());
    assert_eq!(rig.scroll_top.get(), 910.0);
}

#[test]
fn a_reveal_that_keeps_missing_backs_off() {
    let rig = Rig::new();
    rig.revealer.reveal_line(50);
    // First retry a frame on, then each wait doubles: 16, 32, 64, 128, 256,
    // then 500 for good. Ten seconds hidden is a few dozen tries, not 600.
    let mut tries = 0;
    let until = Duration::from_secs(10);
    while let Some(id) = virtual_time::take_due(until, u64::MAX) {
        tries += 1;
        fire_timeout(id);
    }
    assert!(rig.revealer.is_pending());
    assert!((20..=30).contains(&tries), "{tries} tries in ten seconds");
}

#[test]
fn only_the_latest_parked_reveal_runs() {
    let rig = Rig::new();
    rig.revealer.reveal_line(50);
    rig.revealer.reveal_line(80);
    rig.lay_out();
    rig.advance(u64::from(RETRY_MS) * 2);
    // Line 80's middle (1610) at the viewport's middle.
    assert_eq!(rig.scroll_top.get(), 1510.0);
}

#[test]
fn a_cancelled_reveal_never_runs() {
    let rig = Rig::new();
    rig.revealer.reveal_line(50);
    rig.revealer.cancel();
    assert!(!rig.revealer.is_pending());
    rig.lay_out();
    rig.advance(u64::from(RETRY_MS) * 3);
    assert_eq!(rig.scroll_top.get(), 0.0);
}

#[test]
fn a_stopped_revealer_ignores_parked_and_new_requests() {
    let rig = Rig::new();
    rig.revealer.reveal_line(50);
    rig.revealer.stop();
    rig.lay_out();
    rig.advance(u64::from(RETRY_MS) * 3);
    assert_eq!(rig.scroll_top.get(), 0.0);
    rig.revealer.reveal_line(50);
    assert_eq!(
        rig.scroll_top.get(),
        0.0,
        "an unmounted editor does not scroll"
    );
    assert!(!rig.revealer.is_pending());
}

#[test]
fn a_caret_reveal_centres_its_line_then_follows_the_column() {
    let rig = Rig::new();
    let offset = rig
        .model
        .borrow()
        .buffer()
        .offset_of(rinch_code_editor_model::Position::new(60, 2));
    rig.model.borrow_mut().set_cursor(offset);
    rig.revealer.reveal_caret();
    assert!(rig.revealer.is_pending());
    assert!(rig.caret_reveals.borrow().is_empty());

    rig.lay_out();
    rig.advance(u64::from(MAX_RETRY_MS));
    // Line 60's middle (1210) at the viewport's middle.
    assert_eq!(rig.scroll_top.get(), 1110.0);
    assert_eq!(
        *rig.caret_reveals.borrow(),
        vec![false],
        "then the keyboard-style reveal, for the column"
    );
}

#[test]
fn a_new_request_after_misses_retries_a_frame_later() {
    let rig = Rig::new();
    rig.revealer.reveal_line(50);
    // Miss long enough to have backed off to the longest wait.
    rig.advance(2_000);
    assert!(rig.revealer.is_pending());
    rig.revealer.reveal_line(60);
    rig.lay_out();
    rig.advance(u64::from(RETRY_MS));
    assert!(
        !rig.revealer.is_pending(),
        "the new request started again at a frame"
    );
    // Line 60's middle (1210) at the viewport's middle.
    assert_eq!(rig.scroll_top.get(), 1110.0);
}

#[test]
fn a_restore_on_a_laid_out_editor_scrolls_exactly_there_at_once() {
    let rig = Rig::new();
    rig.lay_out();
    rig.revealer.restore(437.0, 0.0);
    assert!(!rig.revealer.is_pending());
    assert_eq!(rig.scroll_top.get(), 437.0, "not centred, not snapped");
    assert!(
        rig.caret_reveals.borrow().is_empty(),
        "the caret is not revealed: the saved view is"
    );
}

#[test]
fn a_restore_is_clamped_into_the_document_as_it_is_now() {
    // A saved offset can outlive the text it was valid for, or the viewport
    // it was taken in; past the end, it stops at the last full page.
    let rig = Rig::new();
    rig.lay_out();
    rig.revealer.restore(5_000.0, 0.0);
    assert_eq!(rig.scroll_top.get(), 100.0 * f64::from(LINE_HEIGHT) - 200.0);
    rig.revealer.restore(-5.0, 0.0);
    assert_eq!(rig.scroll_top.get(), 0.0);
}

#[test]
fn a_restore_before_layout_waits_for_one() {
    let rig = Rig::new();
    rig.revealer.restore(600.0, 0.0);
    assert!(rig.revealer.is_pending());
    assert_eq!(rig.scroll_top.get(), 0.0);
    rig.lay_out();
    rig.advance(u64::from(RETRY_MS));
    assert!(!rig.revealer.is_pending());
    assert_eq!(rig.scroll_top.get(), 600.0);
}

#[test]
fn restore_later_parks_even_on_a_laid_out_editor() {
    // For a component body, which must not write a signal: nothing happens
    // until the timer.
    let rig = Rig::new();
    rig.lay_out();
    rig.revealer.restore_later(600.0, 0.0);
    assert!(rig.revealer.is_pending());
    assert_eq!(rig.scroll_top.get(), 0.0);
    rig.advance(u64::from(RETRY_MS));
    assert_eq!(rig.scroll_top.get(), 600.0);
}

#[test]
fn a_caret_move_cancels_a_parked_restore() {
    let rig = Rig::new();
    rig.revealer.restore(600.0, 0.0);
    rig.revealer.cancel();
    rig.lay_out();
    rig.advance(u64::from(MAX_RETRY_MS));
    assert_eq!(rig.scroll_top.get(), 0.0);
}

#[test]
fn a_stopped_revealer_parks_no_restore() {
    let rig = Rig::new();
    rig.revealer.stop();
    rig.revealer.restore_later(600.0, 0.0);
    assert!(!rig.revealer.is_pending());
}

// ---- the view a document arrived with, until the viewport is live ----------

#[test]
fn a_parked_restore_is_the_documents_view_until_it_runs() {
    let rig = Rig::new();
    rig.revealer.restore(600.0, 0.0);
    assert_eq!(rig.revealer.unapplied_offsets(), Some((600.0, 0.0)));
    rig.lay_out();
    rig.advance(u64::from(RETRY_MS));
    assert_eq!(rig.revealer.unapplied_offsets(), None, "it ran");
}

#[test]
fn a_reveal_replacing_a_parked_restore_keeps_the_documents_view() {
    let rig = Rig::new();
    rig.revealer.restore(600.0, 0.0);
    rig.revealer.reveal_line(50);
    assert_eq!(rig.revealer.unapplied_offsets(), Some((600.0, 0.0)));
}

#[test]
fn a_user_action_before_any_layout_keeps_the_documents_view() {
    let rig = Rig::new();
    rig.revealer.restore(600.0, 0.0);
    rig.revealer.cancel();
    assert_eq!(rig.revealer.unapplied_offsets(), Some((600.0, 0.0)));
}

#[test]
fn a_user_action_on_a_laid_out_viewport_makes_its_scroll_the_documents() {
    // Laid out, but the retry has not fired yet: the user acts on what they
    // see, which from then on is where the document is.
    let rig = Rig::new();
    rig.revealer.restore(600.0, 0.0);
    rig.lay_out();
    rig.revealer.cancel();
    assert_eq!(rig.revealer.unapplied_offsets(), None);
}

#[test]
fn stopping_keeps_the_documents_view_for_unmount_to_save() {
    let rig = Rig::new();
    rig.revealer.restore(600.0, 0.0);
    rig.revealer.stop();
    assert_eq!(rig.revealer.unapplied_offsets(), Some((600.0, 0.0)));
}
