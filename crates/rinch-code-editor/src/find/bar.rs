//! The find widget: the find and replace rows that float over the editor's
//! top right corner. What its controls do is [`mod@super`]; this is only
//! the markup, built once with the editor and shown or hidden by style.

use std::cell::RefCell;
use std::rc::Rc;

use rinch::core::KeyEventData;
use rinch::prelude::*;
use rinch_code_editor_model::{EditorModel, FindStatus, MAX_MATCHES};

use super::styles::{
    ROWS_STYLE, button_style, chevron_style, count_style, field_style, input_style, row_style,
    toggle_style, widget_style,
};
use crate::find::{self, Field, Find};
use crate::focus;
use crate::input::InputCtx;

/// The count line's words for a status.
fn count_text(status: &FindStatus) -> String {
    match status {
        FindStatus::Empty => "No results".into(),
        FindStatus::Invalid(_) => "Invalid regex".into(),
        FindStatus::NoResults => "No results".into(),
        FindStatus::Results {
            current,
            total,
            capped,
        } => {
            let total = if *capped {
                format!("{MAX_MATCHES}+")
            } else {
                total.to_string()
            };
            match current {
                Some(i) => format!("{i} of {total}"),
                None => format!("? of {total}"),
            }
        }
    }
}

/// The status, re-read whenever the document, the selection or the query
/// moves (the `version` and `rev` reads are what make a closure track them).
/// Nothing is searched while the widget is closed: typing with a query left
/// over must not re-run it on every key.
fn status(version: Signal<u64>, find: &Find, model: &Rc<RefCell<EditorModel>>) -> FindStatus {
    version.get();
    find.rev.get();
    if !find.open.get() {
        return FindStatus::Empty;
    }
    find.state.borrow_mut().status(&model.borrow())
}

fn has_results(status: &FindStatus) -> bool {
    matches!(status, FindStatus::Results { .. })
}

/// Build the widget for the editor `ctx` drives. `read_only` hides the
/// replace row and its chevron.
pub(crate) fn find_bar(
    __scope: &mut RenderScope,
    ctx: &InputCtx,
    read_only: Signal<bool>,
) -> NodeHandle {
    let find = ctx.find.clone();
    let version = ctx.version;
    let Find {
        open,
        replace_open,
        query,
        replacement,
        match_case,
        whole_word,
        regex,
        ..
    } = find.clone();

    // The fields are built on their own so their handles can be kept: the
    // shortcuts put the keyboard in them.
    let find_input = {
        let (typed, keyed) = (ctx.clone(), ctx.clone());
        rsx! {
            input {
                r#type: "text",
                placeholder: "Find",
                "aria-label": "Find",
                spellcheck: "false",
                style: input_style(),
                value: {|| query.get()},
                oninput: move |v: String| {
                    query.set(v);
                    find::query_changed(&typed);
                },
                onkeydown: move |k: &KeyEventData| find::field_key(&keyed, Field::Find, k),
            }
        }
    };
    let replace_input = {
        let keyed = ctx.clone();
        rsx! {
            input {
                r#type: "text",
                placeholder: "Replace",
                "aria-label": "Replace",
                spellcheck: "false",
                style: input_style(),
                value: {|| replacement.get()},
                oninput: move |v: String| replacement.set(v),
                onkeydown: move |k: &KeyEventData| find::field_key(&keyed, Field::Replace, k),
            }
        }
    };
    *find.find_input.borrow_mut() = Some(find_input.clone());
    *find.replace_input.borrow_mut() = Some(replace_input.clone());

    let (f1, f2, f3, f4, f5) = (
        find.clone(),
        find.clone(),
        find.clone(),
        find.clone(),
        find.clone(),
    );
    let (m1, m2, m3, m4, m5) = (
        ctx.model.clone(),
        ctx.model.clone(),
        ctx.model.clone(),
        ctx.model.clone(),
        ctx.model.clone(),
    );
    let state = find.state.clone();
    let press = ctx.clone();
    let (c_chev, c_case, c_word, c_regex) = (ctx.clone(), ctx.clone(), ctx.clone(), ctx.clone());
    let (c_prev, c_next, c_close, c_one, c_all) = (
        ctx.clone(),
        ctx.clone(),
        ctx.clone(),
        ctx.clone(),
        ctx.clone(),
    );
    let pressed = |on: bool| if on { "true" } else { "false" };

    rsx! {
        div {
            style: {|| widget_style(open.get())},
            role: "dialog",
            "aria-label": "Find and replace",
            // A press anywhere on the widget lets go of the editor's keyboard,
            // so the fields get their keys (see the `find` module docs). It
            // also shadows the editor root's press handler, which would take
            // the keyboard straight back.
            onmousedown: move || focus::release(&press),

            button {
                style: {|| chevron_style(!read_only.get())},
                title: "Toggle replace",
                "aria-label": "Toggle replace",
                "aria-expanded": {|| pressed(replace_open.get())},
                onclick: move || find::toggle_replace(&c_chev),
                {|| if replace_open.get() { "\u{25BE}" } else { "\u{25B8}" }}
            }

            div {
                style: ROWS_STYLE,
                div {
                    style: row_style(true),
                    div {
                        style: {|| {
                            find.rev.get();
                            field_style(state.borrow().error().is_some())
                        }},
                        {find_input}
                        button {
                            style: {|| toggle_style(match_case.get(), false)},
                            title: "Match case (Alt+C)",
                            "aria-pressed": {|| pressed(match_case.get())},
                            onclick: move || find::toggle(&c_case, match_case),
                            "Aa"
                        }
                        button {
                            style: {|| toggle_style(whole_word.get(), true)},
                            title: "Match whole word (Alt+W)",
                            "aria-pressed": {|| pressed(whole_word.get())},
                            onclick: move || find::toggle(&c_word, whole_word),
                            "ab"
                        }
                        button {
                            style: {|| toggle_style(regex.get(), false)},
                            title: "Use regular expression (Alt+R)",
                            "aria-pressed": {|| pressed(regex.get())},
                            onclick: move || find::toggle(&c_regex, regex),
                            ".*"
                        }
                    }
                    span {
                        style: {|| {
                            let s = status(version, &f1, &m1);
                            count_style(matches!(s, FindStatus::Invalid(_) | FindStatus::NoResults))
                        }},
                        title: {|| match status(version, &f2, &m2) {
                            FindStatus::Invalid(why) => why,
                            _ => String::new(),
                        }},
                        "aria-live": "polite",
                        {|| count_text(&status(version, &f3, &m3))}
                    }
                    button {
                        style: {|| button_style(has_results(&status(version, &f4, &m4)))},
                        title: "Previous match (Shift+Enter)",
                        "aria-label": "Previous match",
                        onclick: move || find::step(&c_prev, false),
                        "\u{2191}"
                    }
                    button {
                        style: {|| button_style(has_results(&status(version, &f5, &m5)))},
                        title: "Next match (Enter)",
                        "aria-label": "Next match",
                        onclick: move || find::step(&c_next, true),
                        "\u{2193}"
                    }
                    button {
                        style: button_style(true),
                        title: "Close (Escape)",
                        "aria-label": "Close",
                        onclick: move || find::close(&c_close),
                        "\u{00D7}"
                    }
                }
                div {
                    style: {|| row_style(replace_open.get() && !read_only.get())},
                    div {
                        style: field_style(false),
                        {replace_input}
                    }
                    button {
                        style: button_style(true),
                        title: "Replace (Enter)",
                        onclick: move || find::replace_one(&c_one),
                        "Replace"
                    }
                    button {
                        style: button_style(true),
                        title: "Replace all (Ctrl+Alt+Enter)",
                        onclick: move || find::replace_all(&c_all),
                        "All"
                    }
                }
            }
        }
    }
}
