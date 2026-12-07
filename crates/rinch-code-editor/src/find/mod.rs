//! Find and replace: the controller behind the find widget.
//!
//! The model crate does the searching ([`FindState`]); this module is the
//! editor's half — the widget's reactive state, the actions its buttons and
//! keys call, and the editor shortcuts that open it. The widget itself is
//! drawn by [`mod@bar`] (styled by [`mod@styles`]), and its match highlights
//! by the layer stack ([`crate::render::match_rects`]).
//!
//! # Shortcuts
//!
//! The editor's, checked before any other key ([`editor_key`]), Monaco's
//! defaults:
//!
//! | Keys | Does |
//! |---|---|
//! | Ctrl/Cmd+F | open, seeded from the selection or the word at the caret |
//! | Ctrl+H, Cmd+Alt+F (Ctrl+Alt+F) | open with the replace row |
//! | F3 / Shift+F3, Cmd+G / Cmd+Shift+G | next / previous match |
//! | Escape | close, while open |
//!
//! Inside the widget's fields ([`field_key`]): Enter and Shift+Enter step
//! through matches (Enter in the replace field replaces), Ctrl+Alt+Enter or
//! Cmd+Enter replaces all, Escape closes, F3 steps, and Alt+C / Alt+W /
//! Alt+R flip match case, whole word and regex.
//!
//! # Keyboard focus
//!
//! The editor takes keys through one process-wide interceptor (see
//! [`mod@crate::focus`]), which hands them to whichever editor holds the
//! keyboard. So while a widget field is being typed in, *no* editor may hold
//! it, or the editor would eat the keystrokes: opening the widget, and any
//! press on it, release this editor's focus first, and the fields then get
//! their keys natively. Escape gives the keyboard back to the text.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rinch::core::{KeyEventData, KeyEventKind, NodeHandle, SelectionDirection, Signal};
use rinch_code_editor_model::{FindState, SearchQuery, word_range_at};

use crate::focus;
use crate::input::InputCtx;

mod bar;
pub(crate) mod styles;

pub(crate) use bar::find_bar;

/// One editor's find widget: what it shows and the search behind it.
/// Cloned freely — every field is shared.
#[derive(Clone)]
pub(crate) struct Find {
    pub state: Rc<RefCell<FindState>>,
    pub open: Signal<bool>,
    pub replace_open: Signal<bool>,
    pub query: Signal<String>,
    pub replacement: Signal<String>,
    pub match_case: Signal<bool>,
    pub whole_word: Signal<bool>,
    pub regex: Signal<bool>,
    /// Bumped when the matches change for a reason the document version does
    /// not cover: a new query, or another document shown.
    pub rev: Signal<u64>,
    /// Where find-as-you-type searches from: the selection's start when the
    /// widget opened, then wherever navigation last landed. Typing a longer
    /// query then refines the match in place instead of running ahead.
    pub search_start: Rc<Cell<usize>>,
    pub find_input: Rc<RefCell<Option<NodeHandle>>>,
    pub replace_input: Rc<RefCell<Option<NodeHandle>>>,
}

impl Find {
    /// Must run in the component body: it creates signals.
    pub(crate) fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FindState::new())),
            open: Signal::new(false),
            replace_open: Signal::new(false),
            query: Signal::new(String::new()),
            replacement: Signal::new(String::new()),
            match_case: Signal::new(false),
            whole_word: Signal::new(false),
            regex: Signal::new(false),
            rev: Signal::new(0),
            search_start: Rc::new(Cell::new(0)),
            find_input: Rc::new(RefCell::new(None)),
            replace_input: Rc::new(RefCell::new(None)),
        }
    }

    /// Another document is now shown: what was found was found in the last.
    pub(crate) fn document_switched(&self) {
        self.state.borrow_mut().invalidate();
        self.search_start.set(0);
        self.bump_rev();
    }

    fn bump_rev(&self) {
        self.rev.update(|r| *r = r.wrapping_add(1));
    }
}

/// Open the widget (with the replace row if `replace` and the document is
/// editable), seeded from the selection, and put the keyboard in its field.
pub(crate) fn open(ctx: &InputCtx, replace: bool) {
    let find = &ctx.find;
    let (seed, start, read_only) = {
        let m = ctx.model.borrow();
        let sel = *m.selections().primary();
        let buffer = m.buffer();
        // From the word at the caret, the search starts at that word, so the
        // match the caret is in is the one selected.
        let (seed, start) = if sel.is_empty() {
            let word = word_range_at(buffer, sel.head);
            let start = word.start;
            let text = buffer.slice(word);
            if is_word(&text) {
                (Some(text), start)
            } else {
                (None, sel.head)
            }
        } else {
            let text = buffer.slice(sel.range());
            (Some(text).filter(|s| !s.contains('\n')), sel.start())
        };
        (seed, start, m.is_read_only())
    };
    find.search_start.set(start);
    let seeded = seed.is_some();
    if let Some(seed) = seed {
        // Monaco: a seed is text to find, so in regex mode it is escaped.
        let seed = if find.regex.get() {
            regex::escape(&seed)
        } else {
            seed
        };
        find.query.set(seed);
    }
    find.open.set(true);
    if replace && !read_only {
        find.replace_open.set(true);
    }
    focus::release(ctx);
    // A seed selects its match even when it is the query already: the caret
    // may be on another occurrence than the one last selected.
    search(ctx, seeded);
    // Monaco: Ctrl+H with something to find already goes to the replace field.
    let to_replace = replace && !read_only && !find.query.with(String::is_empty);
    focus_field(ctx, to_replace);
}

/// Close the widget and give the keyboard back to the text.
pub(crate) fn close(ctx: &InputCtx) {
    ctx.find.open.set(false);
    ctx.take_focus();
    (ctx.blink_restart)();
}

/// The query or a toggle changed: search again, selecting the first match at
/// or after where the search started.
pub(crate) fn query_changed(ctx: &InputCtx) {
    search(ctx, false);
}

/// Take the widget's query into the search and, if it changed or `reselect`,
/// select the first match at or after where the search started.
fn search(ctx: &InputCtx, reselect: bool) {
    let find = &ctx.find;
    let query = SearchQuery {
        pattern: find.query.get(),
        match_case: find.match_case.get(),
        whole_word: find.whole_word.get(),
        regex: find.regex.get(),
    };
    let changed = find.state.borrow_mut().set_query(query);
    if !changed && !reselect {
        return;
    }
    if changed {
        find.bump_rev();
    }
    let found = {
        let mut m = ctx.model.borrow_mut();
        find.state
            .borrow_mut()
            .select_from(&mut m, find.search_start.get())
    };
    if found.is_some() {
        ctx.bump();
        (ctx.after_op)(false);
    }
}

/// Select the next (or previous) match. With nothing to find yet, open the
/// widget instead, as F3 does in Monaco; with the widget closed, step through
/// the last query's matches without reopening it.
pub(crate) fn step(ctx: &InputCtx, forward: bool) {
    let find = &ctx.find;
    if find.query.with(String::is_empty) {
        open(ctx, false);
        return;
    }
    let found = {
        let mut m = ctx.model.borrow_mut();
        let mut state = find.state.borrow_mut();
        if forward {
            state.select_next(&mut m)
        } else {
            state.select_prev(&mut m)
        }
    };
    if let Some(m) = found {
        find.search_start.set(m.start);
        ctx.bump();
        (ctx.after_op)(false);
    }
}

/// Replace the selected match and move to the next one.
pub(crate) fn replace_one(ctx: &InputCtx) {
    let find = &ctx.find;
    let template = find.replacement.get();
    {
        let mut m = ctx.model.borrow_mut();
        find.state.borrow_mut().replace(&mut m, &template);
    }
    let start = ctx.model.borrow().selections().primary().start();
    find.search_start.set(start);
    ctx.bump();
    (ctx.after_op)(false);
}

/// Replace every match, as one undo step.
pub(crate) fn replace_all(ctx: &InputCtx) {
    let find = &ctx.find;
    let template = find.replacement.get();
    let done = {
        let mut m = ctx.model.borrow_mut();
        find.state.borrow_mut().replace_all(&mut m, &template)
    };
    if done.is_some() {
        ctx.bump();
        (ctx.after_op)(false);
    }
}

/// Flip a toggle and search again.
pub(crate) fn toggle(ctx: &InputCtx, which: Signal<bool>) {
    which.update(|on| *on = !*on);
    query_changed(ctx);
}

/// Show or hide the replace row (never in a read-only editor).
pub(crate) fn toggle_replace(ctx: &InputCtx) {
    if ctx.model.borrow().is_read_only() {
        return;
    }
    ctx.find.replace_open.update(|on| *on = !*on);
}

/// Put the keyboard in the find field (or the replace field), its text
/// selected so typing replaces it.
pub(crate) fn focus_field(ctx: &InputCtx, replace: bool) {
    let find = &ctx.find;
    // A read-only editor has no replace row to go to.
    let replace = replace && !ctx.model.borrow().is_read_only();
    let (slot, text) = if replace {
        find.replace_open.set(true);
        (&find.replace_input, find.replacement.get())
    } else {
        (&find.find_input, find.query.get())
    };
    if let Some(input) = slot.borrow().as_ref() {
        input.focus();
        input.set_selection_range(0, text.encode_utf16().count(), SelectionDirection::Forward);
    }
}

/// The editor's find shortcuts, checked before its other keys. `None` when
/// the key is not one of them; otherwise whether it was consumed.
pub(crate) fn editor_key(ctx: &InputCtx, ev: &KeyEventData) -> Option<bool> {
    if ev.kind == KeyEventKind::Up {
        return None;
    }
    let key = ev.key.as_str();
    match key {
        "f" | "F" if ev.ctrl && !ev.alt && !ev.shift => open(ctx, false),
        "f" | "F" if ev.ctrl && ev.alt && !ev.shift => open(ctx, true),
        "h" | "H" if ev.ctrl && !ev.alt && !ev.shift => open(ctx, true),
        "F3" if !ev.ctrl && !ev.alt => step(ctx, !ev.shift),
        // Cmd+G is the Mac's find-next; Ctrl+G is left alone (it is go-to-line
        // elsewhere). Only the web reports Cmd apart from Ctrl.
        "g" | "G" if ev.meta && !ev.alt => step(ctx, !ev.shift),
        "Escape" if ctx.find.open.get() && !ev.ctrl && !ev.alt && !ev.shift => close(ctx),
        _ => return None,
    }
    Some(true)
}

/// Which widget field a key was pressed in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Find,
    Replace,
}

/// A key pressed in one of the widget's fields: `true` if the widget took it,
/// `false` to let the field have it (typing, caret keys, Tab).
pub(crate) fn field_key(ctx: &InputCtx, field: Field, ev: &KeyEventData) -> bool {
    if ev.kind == KeyEventKind::Up {
        return false;
    }
    let find = &ctx.find;
    match ev.key.as_str() {
        "Enter" if (ev.ctrl && ev.alt) || ev.meta => {
            if field == Field::Replace {
                replace_all(ctx);
            }
        }
        "Enter" if field == Field::Replace && !ev.shift && !ev.ctrl && !ev.alt => replace_one(ctx),
        "Enter" if !ev.ctrl && !ev.alt => step(ctx, !ev.shift),
        "F3" if !ev.ctrl && !ev.alt => step(ctx, !ev.shift),
        "Escape" => close(ctx),
        "f" | "F" if ev.ctrl && !ev.alt && !ev.shift => focus_field(ctx, false),
        "f" | "F" if ev.ctrl && ev.alt => focus_field(ctx, true),
        "h" | "H" if ev.ctrl && !ev.alt && !ev.shift => focus_field(ctx, true),
        "g" | "G" if ev.meta && !ev.alt => step(ctx, !ev.shift),
        // By physical key: with Alt held a Mac types `ç`, `∑`, `®`.
        _ if ev.alt && !ev.ctrl && !ev.meta => match ev.code.as_str() {
            "KeyC" => toggle(ctx, find.match_case),
            "KeyW" => toggle(ctx, find.whole_word),
            "KeyR" => toggle(ctx, find.regex),
            _ => return false,
        },
        _ => return false,
    }
    true
}

/// Whether the text at the caret is worth seeding the query with: a word,
/// not the run of spaces or punctuation `word_range_at` may land on.
fn is_word(s: &str) -> bool {
    !s.is_empty()
        && !s.chars().any(char::is_whitespace)
        && s.chars().any(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests;
