//! The layer stack: the document-sized box inside the scroll container that
//! holds everything drawn over the text area, in z order — the current-line
//! band, selections (yours, then collaborators'), the text rows, the caret,
//! and collaborators' carets, dots and name chips — plus the measurement
//! probe.
//!
//! It is document-sized on purpose: it is the scroll spacer, and every child
//! is positioned in document coordinates inside it, so native scrolling
//! places them all with no arithmetic from us (see [`mod@crate::scroll`]).
//! Only the visible slice of rows and overlays is materialized.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use rinch::prelude::*;
use rinch_code_editor_model::{EditorModel, Grid, RemotePresence};

// Imported by name, not called through a module path: the rsx `for` macro
// captures and clones the idents its iterator expression names, and a module
// path is not a value.
use crate::find::Find;
use crate::find::styles::match_rect_style;
use crate::presence::{ChipClock, remote_carets, remote_chips, remote_dots, remote_rects};
use crate::render::{match_rects, selection_rects, text_rows};
use crate::styles::{
    caret_style, current_line_style, layers_style, line_style, remote_caret_style,
    remote_chip_style, remote_dot_style, remote_sel_rect_style, sel_rect_style,
};
use crate::theme::EditorTheme;

/// What the layer stack draws from. Everything reactive is a `Copy` signal or
/// memo, read inside the closures that need it.
pub(crate) struct Layers<F: Fn() + 'static> {
    pub model: Rc<RefCell<EditorModel>>,
    pub grid: Grid,
    pub version: Signal<u64>,
    pub visible: Memo<Range<usize>>,
    pub cell_w: Memo<f32>,
    pub content_w: Memo<f32>,
    pub content_h: Memo<f32>,
    pub current_line: Memo<usize>,
    pub caret: Memo<(usize, usize)>,
    pub focused: Signal<bool>,
    /// The blinker's visible half. The blinker itself is an `Rc`, which a
    /// reactive style block must not capture, so only this `Copy` signal is
    /// handed over.
    pub blink_visible: Signal<bool>,
    pub peers: Signal<Vec<RemotePresence>>,
    pub chip_tick: Signal<u64>,
    pub chips: Rc<ChipClock>,
    pub theme: Signal<EditorTheme>,
    pub stop_after: Signal<usize>,
    /// The hidden span whose width measures one monospace cell.
    pub probe: NodeHandle,
    /// The find widget, whose matches are drawn here.
    pub find: Find,
    /// Mouse placement and drag selection; see [`crate::mouse::text_mousedown`].
    pub on_mousedown: F,
}

/// Build the layer stack. The mousedown handler goes here — document-sized and
/// scrolling with the text — so a press's element-relative position is already
/// a document position.
pub(crate) fn layer_stack<F: Fn() + 'static>(
    __scope: &mut RenderScope,
    l: Layers<F>,
) -> NodeHandle {
    let Layers {
        model,
        grid,
        version,
        visible,
        cell_w,
        content_w,
        content_h,
        current_line,
        caret,
        focused,
        blink_visible,
        peers,
        chip_tick,
        chips,
        theme,
        stop_after,
        probe,
        find,
        on_mousedown: on_text_mousedown,
    } = l;

    // The layer stack, sized to the whole document (the scroll spacer). Children
    // are z-ordered: current-line band, selection, text, caret. Only the visible
    // slice of rows is materialized; the caret and current-line band are single
    // elements positioned in document coordinates, so native scroll places them.
    rsx! {
        div {
            style: { move || layers_style(content_w.get(), content_h.get()) },
            onmousedown: on_text_mousedown,

            // Current-line band (z 0) — full width, no measurement needed.
            div {
                style: { move || current_line_style(current_line.get()) },
            }

            // Selection rectangles (z 1) — behind the glyphs, visible slice only.
            for rect in selection_rects(version, visible, &model, grid) {
                div {
                    key: rect.key,
                    style: {
                        move || {
                            sel_rect_style(rect.line, rect.start_vcol, rect.end_vcol, cell_w.get())
                        }
                    },
                }
            }

            // Collaborators' selections (z 1) — emitted after the local ones so
            // that at equal depth, DOM order puts a peer's tint over yours.
            // Find matches: after the selection, at its depth, so a match
            // shows over a selection (see `find_styles::match_rect_style`).
            for rect in match_rects(version, visible, &find, &model, grid) {
                div {
                    key: rect.key.clone(),
                    style: {
                        move || {
                            match_rect_style(
                                rect.line,
                                rect.start_vcol,
                                rect.end_vcol,
                                cell_w.get(),
                                rect.current,
                            )
                        }
                    },
                }
            }

            for rect in remote_rects(version, visible, peers, &model, grid) {
                div {
                    key: format!("{}:{}", rect.peer, rect.span.line),
                    style: {
                        move || {
                            remote_sel_rect_style(
                                rect.span.line,
                                rect.span.start_vcol,
                                rect.span.end_vcol,
                                cell_w.get(),
                                rect.tint,
                            )
                        }
                    },
                }
            }

            // Text rows (z 2) — visible slice only.
            for line in text_rows(version, visible, &model, theme, stop_after) {
                div {
                    key: line.number,
                    style: line_style(line.top),
                    for seg in line.segs.clone() {
                        span {
                            key: seg.key,
                            style: seg.style.clone(),
                            { seg.text }
                        }
                    }
                }
            }

            // Caret (z 3) — in front of the text. Shown only while the editor
            // is focused and the blink is in its visible half; toggling
            // `display` at an unchanged position keeps rinch's dirty-region
            // fast path (a caret *move* is what forces the full repaint).
            div {
                style: {
                    move || {
                        let (line, vcol) = caret.get();
                        let shown = focused.get() && blink_visible.get();
                        caret_style(line, vcol, cell_w.get(), shown)
                    }
                },
            }

            // Collaborators' carets (z 3) — solid, never blinking: a blink means
            // "your next keystroke lands here", which is a claim only the local
            // caret can make.
            //
            // The `let`s live *inside* the style block, not in front of the
            // element: a reactive style is re-evaluated on every effect run, so
            // it may not move a non-`Copy` capture, and a `PresenceCaret` owns
            // its name. Lifting the `Copy` fields out inside the block satisfies
            // that (the block's setup runs each time, then returns the closure)
            // without putting bindings in front of the element, where the macro
            // would also copy them into the key closure and warn them unused.
            for c in remote_carets(version, visible, peers, &model, grid) {
                div {
                    key: c.peer,
                    style: {
                        let (line, vcol) = (c.line, c.vcol);
                        let (reversed, color) = (c.reversed, c.color);
                        move || remote_caret_style(line, vcol, cell_w.get(), reversed, color)
                    },
                }
            }

            // The dot capping an idle collaborator's caret (z 4), and the name
            // chip that replaces it while they are active. They are two loops
            // over two disjoint lists rather than one list with a visibility
            // flag: reconciliation reuses a node whose key has not changed, so a
            // flag read at build time would never be re-read. Moving a peer
            // between the lists is an insertion and a removal, which it handles.
            for c in remote_dots(version, visible, peers, chip_tick, &chips, &model, grid) {
                div {
                    key: c.peer,
                    style: {
                        let (line, vcol) = (c.line, c.vcol);
                        let (reversed, color) = (c.reversed, c.color);
                        move || remote_dot_style(line, vcol, cell_w.get(), reversed, color)
                    },
                }
            }

            for c in remote_chips(version, visible, peers, chip_tick, &chips, &model, grid) {
                // The one binding that has to sit out here: the chip's text is a
                // child node, and the style effect below captures `c` by move.
                let name = c.name.clone();
                div {
                    // The name is part of the key, so a rename rebuilds the chip
                    // — a text child is written once, when the node is built.
                    key: format!("{}:{}", c.peer, name),
                    style: {
                        let (line, vcol) = (c.line, c.vcol);
                        let (reversed, color) = (c.reversed, c.color);
                        let label = c.label_color;
                        move || {
                            remote_chip_style(line, vcol, cell_w.get(), reversed, color, label)
                        }
                    },
                    { name.clone() }
                }
            }

            // The measurement probe (hidden).
            { probe }
        }
    }
}
