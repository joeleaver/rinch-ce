//! Inline styles for the find widget and its match highlights. Every colour
//! is a `--rce-*` property (see [`mod@crate::theme`]), so an embedder that
//! themes the editor themes the widget with it.

use crate::styles::{LINE_HEIGHT, TEXT_PAD_LEFT};
use crate::theme::var;

/// Font for the widget's labels and buttons: the embedder's UI font, not the
/// editor's monospace.
const UI_FONT: &str = "system-ui,-apple-system,'Segoe UI',sans-serif";
const MONO_FONT: &str = "'DejaVu Sans Mono','Cascadia Mono',monospace";

/// The widget: pinned to the top right of the editor, over the text, clear
/// of the vertical scrollbar. Hidden with `display:none` rather than removed,
/// so its fields (and their handles) live as long as the editor.
pub(crate) fn widget_style(open: bool) -> String {
    format!(
        "position:absolute; top:0; right:18px; z-index:10; display:{}; \
         flex-direction:row; gap:4px; padding:5px 6px 5px 2px; \
         background:{}; color:{}; border:1px solid {}; border-top:0; \
         border-radius:0 0 3px 3px; box-shadow:0 4px 12px rgba(0,0,0,0.25); \
         font-family:{UI_FONT}; font-size:13px; line-height:16px;",
        if open { "flex" } else { "none" },
        var::WIDGET_BACKGROUND,
        var::WIDGET_FOREGROUND,
        var::WIDGET_BORDER,
    )
}

/// The chevron that shows the replace row; as tall as both rows.
pub(crate) fn chevron_style(shown: bool) -> String {
    format!(
        "display:{}; width:16px; padding:0; border:0; border-radius:2px; \
         background:transparent; color:{}; font-size:11px; cursor:pointer;",
        if shown { "block" } else { "none" },
        var::WIDGET_FOREGROUND,
    )
}

pub(crate) const ROWS_STYLE: &str = "display:flex; flex-direction:column; gap:4px;";

pub(crate) fn row_style(shown: bool) -> String {
    format!(
        "display:{}; flex-direction:row; align-items:center; gap:3px;",
        if shown { "flex" } else { "none" }
    )
}

/// A text field's frame: the input and, for the find field, its toggles.
/// The edge turns the error colour while the regex is invalid.
pub(crate) fn field_style(invalid: bool) -> String {
    format!(
        "display:flex; flex-direction:row; align-items:center; width:240px; \
         height:24px; padding:0 2px 0 6px; box-sizing:border-box; \
         background:{}; border:1px solid {}; border-radius:2px;",
        var::INPUT_BACKGROUND,
        if invalid {
            var::ERROR
        } else {
            var::WIDGET_BORDER
        },
    )
}

pub(crate) fn input_style() -> String {
    format!(
        "flex:1 1 auto; min-width:0; height:20px; padding:0; border:0; outline:none; \
         background:transparent; color:{}; font-family:{MONO_FONT}; font-size:13px;",
        var::FOREGROUND,
    )
}

/// Match case, whole word, regex. A switched-on toggle is tinted and edged.
pub(crate) fn toggle_style(on: bool, underline: bool) -> String {
    format!(
        "width:22px; height:18px; margin-left:1px; padding:0; border-radius:2px; \
         border:1px solid {}; background:{}; color:{}; opacity:{}; cursor:pointer; \
         font-family:{MONO_FONT}; font-size:11px; font-weight:600; text-decoration:{};",
        if on {
            var::TOGGLE_ACTIVE_BORDER
        } else {
            "transparent"
        },
        if on {
            var::TOGGLE_ACTIVE
        } else {
            "transparent"
        },
        var::WIDGET_FOREGROUND,
        if on { "1" } else { "0.8" },
        if underline { "underline" } else { "none" },
    )
}

/// "3 of 12", "No results", "Invalid regex".
pub(crate) fn count_style(bad: bool) -> String {
    format!(
        "min-width:88px; padding:0 4px; font-size:12px; white-space:nowrap; color:{};",
        if bad {
            var::ERROR
        } else {
            var::WIDGET_FOREGROUND
        },
    )
}

/// The previous / next / close and Replace / All buttons.
pub(crate) fn button_style(enabled: bool) -> String {
    format!(
        "height:22px; min-width:22px; padding:0 5px; border:0; border-radius:2px; \
         background:transparent; color:{}; opacity:{}; font-family:{UI_FONT}; \
         font-size:13px; cursor:{};",
        var::WIDGET_FOREGROUND,
        if enabled { "1" } else { "0.45" },
        if enabled { "pointer" } else { "default" },
    )
}

/// One line's piece of a match, under the text like the selection, and
/// drawn after it so the match shows over a selection. `cw` is the measured
/// cell advance.
pub(crate) fn match_rect_style(
    line: usize,
    start_vcol: usize,
    end_vcol: usize,
    cw: f32,
    current: bool,
) -> String {
    let (background, border) = if current {
        (var::FIND_MATCH_CURRENT, var::FIND_MATCH_BORDER)
    } else {
        (var::FIND_MATCH, "transparent")
    };
    format!(
        "position:absolute; z-index:1; top:{}px; left:{}px; width:{}px; \
         height:{LINE_HEIGHT}px; box-sizing:border-box; background:{background}; \
         border:1px solid {border}; border-radius:2px;",
        line as f32 * LINE_HEIGHT,
        TEXT_PAD_LEFT + start_vcol as f32 * cw,
        (end_vcol - start_vcol) as f32 * cw,
    )
}
