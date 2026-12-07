//! The editor's colours: the syntax tokens and the chrome around them.
//!
//! An [`EditorTheme`] is the two halves Monaco's `defineTheme` covers — token
//! colours (`Theme`, the same type the highlighter resolves scopes against)
//! and the chrome (`editor.background`, `editorLineNumber.foreground`, …,
//! here [`Chrome`]). The component takes one as its `theme` prop, a signal, so
//! a light/dark switch is a write to it: the text, the caret, the history and
//! the scroll position all stay, and only the colours change.
//!
//! # Matching an application's own design tokens
//!
//! Every chrome colour is drawn through a CSS custom property, defaulting to
//! the theme's value:
//!
//! | Property | Colours | Default from |
//! |---|---|---|
//! | `--rce-background` | the text area | [`Chrome::background`] |
//! | `--rce-foreground` | text with no token colour of its own | [`Chrome::foreground`] |
//! | `--rce-gutter-background` | the line-number gutter | [`Chrome::gutter_background`] |
//! | `--rce-line-number` | line numbers | [`Chrome::line_number`] |
//! | `--rce-current-line` | the band behind the caret's line | [`Chrome::current_line`] |
//! | `--rce-selection` | selected text's background | [`Chrome::selection`] |
//! | `--rce-caret` | the caret | [`Chrome::caret`] |
//! | `--rce-overflow-background` | the "Show more" chip on a capped long line | [`Chrome::overflow_background`] |
//! | `--rce-overflow-foreground` | its text | [`Chrome::overflow_foreground`] |
//! | `--rce-find-match` | every match of the find widget's query | [`Chrome::find_match`] |
//! | `--rce-find-match-current` | the match the selection is on | [`Chrome::find_match_current`] |
//! | `--rce-find-match-border` | its outline | [`Chrome::find_match_border`] |
//! | `--rce-widget-background` | the find widget | [`Chrome::widget_background`] |
//! | `--rce-widget-foreground` | its text and icons | [`Chrome::widget_foreground`] |
//! | `--rce-widget-border` | its edge, and its fields' edges | [`Chrome::widget_border`] |
//! | `--rce-input-background` | its text fields | [`Chrome::input_background`] |
//! | `--rce-toggle-active` | a switched-on toggle (match case, whole word, regex) | [`Chrome::toggle_active`] |
//! | `--rce-toggle-active-border` | that toggle's edge | [`Chrome::toggle_active_border`] |
//! | `--rce-error` | an invalid regex: its field's edge and the message | [`Chrome::error`] |
//!
//! Set any of them on an ancestor — `--rce-background: var(--app-surface)` —
//! and it wins over the theme, with no specificity to fight: the editor's
//! inline styles read the property first and fall back to the theme's value,
//! which the editor root carries as `--rce-default-*`. The same pattern
//! rinch's own rich-text editor uses for its colours. Token colours have no
//! properties: there are dozens, and a theme is the unit they come in.

use rinch_code_editor_model::{Rgba, Style, Theme};

/// The colours around the text. See the [module docs](self) for the CSS
/// custom property that can override each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chrome {
    pub background: Rgba,
    /// Text that no token rule colours. Also the theme's default token
    /// foreground, so plain text and `--rce-foreground` agree.
    pub foreground: Rgba,
    pub gutter_background: Rgba,
    pub line_number: Rgba,
    pub current_line: Rgba,
    pub selection: Rgba,
    pub caret: Rgba,
    pub overflow_background: Rgba,
    pub overflow_foreground: Rgba,
    /// Every visible match of the find widget's query, drawn under the text
    /// and over the selection — so give it some transparency.
    pub find_match: Rgba,
    /// The match the selection is on: the one *next*, *previous* and
    /// *replace* act on. Also drawn over the selection.
    pub find_match_current: Rgba,
    pub find_match_border: Rgba,
    pub widget_background: Rgba,
    pub widget_foreground: Rgba,
    pub widget_border: Rgba,
    pub input_background: Rgba,
    pub toggle_active: Rgba,
    pub toggle_active_border: Rgba,
    pub error: Rgba,
}

/// A complete colour scheme for the editor: syntax tokens and chrome.
///
/// [`dark`](Self::dark) is VS Code's Dark+ and the default; [`light`](Self::light)
/// is its Light+. Build your own by starting from either and replacing what
/// differs — the fields are public.
#[derive(Clone, Debug)]
pub struct EditorTheme {
    /// Token colours, resolved by the highlighter. Its default foreground
    /// colours text no rule matches, which the editor draws as
    /// `--rce-foreground`, so keep it equal to [`Chrome::foreground`].
    pub tokens: Theme,
    pub chrome: Chrome,
}

impl Default for EditorTheme {
    fn default() -> Self {
        Self::dark()
    }
}

impl EditorTheme {
    /// VS Code's Dark+ — the editor's look before themes existed.
    pub fn dark() -> Self {
        Self {
            tokens: dark_tokens(),
            chrome: Chrome {
                background: Rgba::rgb(0x1e, 0x1e, 0x1e),
                foreground: Rgba::rgb(0xd4, 0xd4, 0xd4),
                gutter_background: Rgba::rgb(0x1e, 0x1e, 0x1e),
                line_number: Rgba::rgb(0x6e, 0x76, 0x81),
                current_line: Rgba::rgb(0x2a, 0x2d, 0x2e),
                selection: Rgba::rgb(0x26, 0x4f, 0x78),
                caret: Rgba::rgb(0xae, 0xaf, 0xad),
                overflow_background: Rgba::rgb(0x0e, 0x63, 0x9c),
                overflow_foreground: Rgba::rgb(0xff, 0xff, 0xff),
                find_match: Rgba::new(0xea, 0x5c, 0x00, 0x55),
                find_match_current: Rgba::new(0x51, 0x5c, 0x6a, 0xcc),
                find_match_border: Rgba::rgb(0x8a, 0x9a, 0xae),
                widget_background: Rgba::rgb(0x25, 0x25, 0x26),
                widget_foreground: Rgba::rgb(0xcc, 0xcc, 0xcc),
                widget_border: Rgba::rgb(0x45, 0x45, 0x45),
                input_background: Rgba::rgb(0x3c, 0x3c, 0x3c),
                toggle_active: Rgba::new(0x24, 0x89, 0xdb, 0x82),
                toggle_active_border: Rgba::rgb(0x00, 0x7a, 0xcc),
                error: Rgba::rgb(0xf4, 0x87, 0x71),
            },
        }
    }

    /// VS Code's Light+.
    ///
    /// Light+ marks the current line with a border rather than a fill; a
    /// border here would shift the text, so the band is the lightest grey that
    /// still reads against white.
    pub fn light() -> Self {
        Self {
            tokens: light_tokens(),
            chrome: Chrome {
                background: Rgba::rgb(0xff, 0xff, 0xff),
                foreground: Rgba::rgb(0x00, 0x00, 0x00),
                gutter_background: Rgba::rgb(0xff, 0xff, 0xff),
                line_number: Rgba::rgb(0x23, 0x78, 0x93),
                current_line: Rgba::rgb(0xf3, 0xf3, 0xf3),
                selection: Rgba::rgb(0xad, 0xd6, 0xff),
                caret: Rgba::rgb(0x00, 0x00, 0x00),
                overflow_background: Rgba::rgb(0x00, 0x7a, 0xcc),
                overflow_foreground: Rgba::rgb(0xff, 0xff, 0xff),
                find_match: Rgba::new(0xea, 0x5c, 0x00, 0x55),
                find_match_current: Rgba::new(0xa8, 0xac, 0x94, 0xcc),
                find_match_border: Rgba::rgb(0x6e, 0x74, 0x66),
                widget_background: Rgba::rgb(0xf3, 0xf3, 0xf3),
                widget_foreground: Rgba::rgb(0x61, 0x61, 0x61),
                widget_border: Rgba::rgb(0xc8, 0xc8, 0xc8),
                input_background: Rgba::rgb(0xff, 0xff, 0xff),
                toggle_active: Rgba::new(0x00, 0x90, 0xf1, 0x33),
                toggle_active_border: Rgba::rgb(0x00, 0x7a, 0xcc),
                error: Rgba::rgb(0xa1, 0x26, 0x0d),
            },
        }
    }

    /// The `--rce-default-*` declarations the editor root carries: the
    /// fallback each chrome property resolves to when no ancestor sets it.
    pub(crate) fn default_properties(&self) -> String {
        let c = &self.chrome;
        [
            ("background", c.background),
            ("foreground", c.foreground),
            ("gutter-background", c.gutter_background),
            ("line-number", c.line_number),
            ("current-line", c.current_line),
            ("selection", c.selection),
            ("caret", c.caret),
            ("overflow-background", c.overflow_background),
            ("overflow-foreground", c.overflow_foreground),
            ("find-match", c.find_match),
            ("find-match-current", c.find_match_current),
            ("find-match-border", c.find_match_border),
            ("widget-background", c.widget_background),
            ("widget-foreground", c.widget_foreground),
            ("widget-border", c.widget_border),
            ("input-background", c.input_background),
            ("toggle-active", c.toggle_active),
            ("toggle-active-border", c.toggle_active_border),
            ("error", c.error),
        ]
        .iter()
        .map(|(name, color)| format!("--rce-default-{name}:{};", color.to_css()))
        .collect()
    }
}

/// Each chrome colour as the editor's inline styles spell it:
/// `var(--rce-<name>, var(--rce-default-<name>))` — the property an embedder
/// may set, falling back to the theme's value on the editor root.
pub(crate) mod var {
    pub(crate) const BACKGROUND: &str = "var(--rce-background, var(--rce-default-background))";
    pub(crate) const FOREGROUND: &str = "var(--rce-foreground, var(--rce-default-foreground))";
    pub(crate) const GUTTER_BACKGROUND: &str =
        "var(--rce-gutter-background, var(--rce-default-gutter-background))";
    pub(crate) const LINE_NUMBER: &str = "var(--rce-line-number, var(--rce-default-line-number))";
    pub(crate) const CURRENT_LINE: &str =
        "var(--rce-current-line, var(--rce-default-current-line))";
    pub(crate) const SELECTION: &str = "var(--rce-selection, var(--rce-default-selection))";
    pub(crate) const CARET: &str = "var(--rce-caret, var(--rce-default-caret))";
    pub(crate) const OVERFLOW_BACKGROUND: &str =
        "var(--rce-overflow-background, var(--rce-default-overflow-background))";
    pub(crate) const OVERFLOW_FOREGROUND: &str =
        "var(--rce-overflow-foreground, var(--rce-default-overflow-foreground))";
    pub(crate) const FIND_MATCH: &str = "var(--rce-find-match, var(--rce-default-find-match))";
    pub(crate) const FIND_MATCH_CURRENT: &str =
        "var(--rce-find-match-current, var(--rce-default-find-match-current))";
    pub(crate) const FIND_MATCH_BORDER: &str =
        "var(--rce-find-match-border, var(--rce-default-find-match-border))";
    pub(crate) const WIDGET_BACKGROUND: &str =
        "var(--rce-widget-background, var(--rce-default-widget-background))";
    pub(crate) const WIDGET_FOREGROUND: &str =
        "var(--rce-widget-foreground, var(--rce-default-widget-foreground))";
    pub(crate) const WIDGET_BORDER: &str =
        "var(--rce-widget-border, var(--rce-default-widget-border))";
    pub(crate) const INPUT_BACKGROUND: &str =
        "var(--rce-input-background, var(--rce-default-input-background))";
    pub(crate) const TOGGLE_ACTIVE: &str =
        "var(--rce-toggle-active, var(--rce-default-toggle-active))";
    pub(crate) const TOGGLE_ACTIVE_BORDER: &str =
        "var(--rce-toggle-active-border, var(--rce-default-toggle-active-border))";
    pub(crate) const ERROR: &str = "var(--rce-error, var(--rce-default-error))";
}

fn hex(s: &str) -> Rgba {
    Rgba::from_hex(s).expect("theme colour literals are valid hex")
}

/// Dark+ token colours.
pub(crate) fn dark_tokens() -> Theme {
    Theme::builder()
        .default_foreground(hex("#d4d4d4"))
        .rule("keyword", Style::fg(hex("#569cd6")))
        .rule("keyword.control", Style::fg(hex("#c586c0")))
        .rule("keyword.controlflow", Style::fg(hex("#c586c0")))
        .rule("conditional", Style::fg(hex("#c586c0")))
        .rule("repeat", Style::fg(hex("#c586c0")))
        .rule("function", Style::fg(hex("#dcdcaa")))
        .rule("function.macro", Style::fg(hex("#dcdcaa")))
        .rule("constructor", Style::fg(hex("#4ec9b0")))
        .rule("type", Style::fg(hex("#4ec9b0")))
        .rule("type.builtin", Style::fg(hex("#4ec9b0")))
        .rule("namespace", Style::fg(hex("#4ec9b0")))
        .rule("module", Style::fg(hex("#4ec9b0")))
        .rule("string", Style::fg(hex("#ce9178")))
        .rule("string.escape", Style::fg(hex("#d7ba7d")))
        .rule("escape", Style::fg(hex("#d7ba7d")))
        .rule("character", Style::fg(hex("#ce9178")))
        .rule("number", Style::fg(hex("#b5cea8")))
        .rule("float", Style::fg(hex("#b5cea8")))
        .rule("boolean", Style::fg(hex("#569cd6")))
        .rule("constant", Style::fg(hex("#4fc1ff")))
        .rule("constant.builtin", Style::fg(hex("#569cd6")))
        .rule("comment", Style::fg(hex("#6a9955")))
        .rule("variable", Style::fg(hex("#9cdcfe")))
        .rule("variable.builtin", Style::fg(hex("#569cd6")))
        .rule("variable.parameter", Style::fg(hex("#9cdcfe")))
        .rule("property", Style::fg(hex("#9cdcfe")))
        .rule("field", Style::fg(hex("#9cdcfe")))
        .rule("attribute", Style::fg(hex("#dcdcaa")))
        .rule("label", Style::fg(hex("#c8c8c8")))
        .rule("tag", Style::fg(hex("#569cd6")))
        .rule("operator", Style::fg(hex("#d4d4d4")))
        .rule("punctuation", Style::fg(hex("#d4d4d4")))
        .build()
}

/// Light+ token colours, scope for scope against [`dark_tokens`].
pub(crate) fn light_tokens() -> Theme {
    Theme::builder()
        .default_foreground(hex("#000000"))
        .rule("keyword", Style::fg(hex("#0000ff")))
        .rule("keyword.control", Style::fg(hex("#af00db")))
        .rule("keyword.controlflow", Style::fg(hex("#af00db")))
        .rule("conditional", Style::fg(hex("#af00db")))
        .rule("repeat", Style::fg(hex("#af00db")))
        .rule("function", Style::fg(hex("#795e26")))
        .rule("function.macro", Style::fg(hex("#795e26")))
        .rule("constructor", Style::fg(hex("#267f99")))
        .rule("type", Style::fg(hex("#267f99")))
        .rule("type.builtin", Style::fg(hex("#267f99")))
        .rule("namespace", Style::fg(hex("#267f99")))
        .rule("module", Style::fg(hex("#267f99")))
        .rule("string", Style::fg(hex("#a31515")))
        .rule("string.escape", Style::fg(hex("#ee0000")))
        .rule("escape", Style::fg(hex("#ee0000")))
        .rule("character", Style::fg(hex("#a31515")))
        .rule("number", Style::fg(hex("#098658")))
        .rule("float", Style::fg(hex("#098658")))
        .rule("boolean", Style::fg(hex("#0000ff")))
        .rule("constant", Style::fg(hex("#0070c1")))
        .rule("constant.builtin", Style::fg(hex("#0000ff")))
        .rule("comment", Style::fg(hex("#008000")))
        .rule("variable", Style::fg(hex("#001080")))
        .rule("variable.builtin", Style::fg(hex("#0000ff")))
        .rule("variable.parameter", Style::fg(hex("#001080")))
        .rule("property", Style::fg(hex("#001080")))
        .rule("field", Style::fg(hex("#001080")))
        .rule("attribute", Style::fg(hex("#795e26")))
        .rule("label", Style::fg(hex("#000000")))
        .rule("tag", Style::fg(hex("#800000")))
        .rule("operator", Style::fg(hex("#000000")))
        .rule("punctuation", Style::fg(hex("#000000")))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule_scopes() -> Vec<&'static str> {
        vec![
            "keyword",
            "keyword.control",
            "keyword.controlflow",
            "conditional",
            "repeat",
            "function",
            "function.macro",
            "constructor",
            "type",
            "type.builtin",
            "namespace",
            "module",
            "string",
            "string.escape",
            "escape",
            "character",
            "number",
            "float",
            "boolean",
            "constant",
            "constant.builtin",
            "comment",
            "variable",
            "variable.builtin",
            "variable.parameter",
            "property",
            "field",
            "attribute",
            "label",
            "tag",
            "operator",
            "punctuation",
        ]
    }

    #[test]
    fn light_and_dark_colour_the_same_scopes() {
        let (dark, light) = (dark_tokens(), light_tokens());
        for scope in rule_scopes() {
            assert!(dark.has_rule_for(scope), "dark: {scope}");
            assert!(light.has_rule_for(scope), "light: {scope}");
        }
    }

    #[test]
    fn each_themes_plain_text_matches_its_chrome_foreground() {
        for theme in [EditorTheme::dark(), EditorTheme::light()] {
            let default = theme
                .tokens
                .color(theme.tokens.default_metadata().foreground());
            assert_eq!(default, Some(theme.chrome.foreground));
        }
    }

    #[test]
    fn the_root_carries_every_chrome_default() {
        let props = EditorTheme::light().default_properties();
        assert!(
            props.contains("--rce-default-background:#ffffff;"),
            "{props}"
        );
        assert!(
            props.contains("--rce-default-selection:#add6ff;"),
            "{props}"
        );
        assert_eq!(props.matches("--rce-default-").count(), 19);
    }

    #[test]
    fn every_chrome_var_reads_the_override_then_a_default_the_root_sets() {
        let props = EditorTheme::dark().default_properties();
        for v in [
            var::BACKGROUND,
            var::FOREGROUND,
            var::GUTTER_BACKGROUND,
            var::LINE_NUMBER,
            var::CURRENT_LINE,
            var::SELECTION,
            var::CARET,
            var::OVERFLOW_BACKGROUND,
            var::OVERFLOW_FOREGROUND,
            var::FIND_MATCH,
            var::FIND_MATCH_CURRENT,
            var::FIND_MATCH_BORDER,
            var::WIDGET_BACKGROUND,
            var::WIDGET_FOREGROUND,
            var::WIDGET_BORDER,
            var::INPUT_BACKGROUND,
            var::TOGGLE_ACTIVE,
            var::TOGGLE_ACTIVE_BORDER,
            var::ERROR,
        ] {
            let name = v
                .strip_prefix("var(--rce-")
                .and_then(|r| r.split_once(','))
                .map(|(n, _)| n)
                .expect("var(--rce-<name>, …)");
            assert_eq!(
                v,
                format!("var(--rce-{name}, var(--rce-default-{name}))"),
                "{v}"
            );
            assert!(props.contains(&format!("--rce-default-{name}:")), "{name}");
        }
    }
}
