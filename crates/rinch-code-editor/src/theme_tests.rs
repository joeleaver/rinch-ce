//! The `theme` prop on a mounted editor: chrome and token colours, and a
//! switch that changes nothing but colour.

use rinch::core::Signal;

use crate::test_mount::{Mounted, press, press_ctrl, styles_under};
use crate::theme::var;
use crate::{CodeEditor, EditorHandle, EditorTheme};

fn mount(text: &str, language: &str, theme: Signal<EditorTheme>) -> Mounted {
    Mounted::mount_props(CodeEditor {
        text: text.to_string(),
        language: language.to_string(),
        theme,
        handle: Some(EditorHandle::new()),
        ..Default::default()
    })
}

fn root_style(ed: &Mounted) -> String {
    ed.root.get_attribute("style").unwrap_or_default()
}

#[test]
fn an_editor_without_a_theme_is_dark() {
    let ed = Mounted::mount("", Signal::new(false));
    let style = root_style(&ed);
    assert!(
        style.contains("--rce-default-background:#1e1e1e;"),
        "{style}"
    );
    assert!(
        style.contains("--rce-default-foreground:#d4d4d4;"),
        "{style}"
    );
}

#[test]
fn every_chrome_colour_reads_its_custom_property_first() {
    // Override-able from an ancestor: no chrome colour is a literal.
    let ed = mount("one\ntwo", "", Signal::new(EditorTheme::dark()));
    let styles = styles_under(&ed.root).join("\n");
    for v in [
        var::BACKGROUND,
        var::FOREGROUND,
        var::GUTTER_BACKGROUND,
        var::LINE_NUMBER,
        var::CURRENT_LINE,
        var::CARET,
    ] {
        assert!(styles.contains(v), "{v} is drawn somewhere");
    }
    for literal in ["#1e1e1e", "#6e7681", "#2a2d2e", "#aeafad"] {
        let uses: Vec<_> = styles
            .lines()
            .filter(|l| l.contains(literal) && !l.contains("--rce-default-"))
            .collect();
        assert!(uses.is_empty(), "{literal} hard-coded in {uses:?}");
    }
}

#[test]
fn plain_text_is_drawn_in_the_foreground_property() {
    let ed = mount("plain", "", Signal::new(EditorTheme::dark()));
    let styles = styles_under(&ed.root);
    assert!(
        styles
            .iter()
            .any(|s| s == &format!("color:{}", var::FOREGROUND)),
        "{styles:?}"
    );
}

#[test]
fn switching_the_theme_recolours_the_chrome_without_a_remount() {
    let theme = Signal::new(EditorTheme::dark());
    let ed = mount("abc", "", theme);
    assert!(press("x"));

    theme.set(EditorTheme::light());
    let style = root_style(&ed);
    assert!(
        style.contains("--rce-default-background:#ffffff;"),
        "{style}"
    );
    assert!(
        style.contains("--rce-default-selection:#add6ff;"),
        "{style}"
    );

    // Nothing but colour changed: the text and its history are intact.
    assert_eq!(ed.handle.text(), "xabc");
    assert!(press_ctrl("z"));
    assert_eq!(ed.handle.text(), "abc");
}

#[cfg(feature = "lang-rust")]
#[test]
fn switching_the_theme_recolours_the_tokens() {
    let theme = Signal::new(EditorTheme::dark());
    let ed = mount("fn main() {}", "rust", theme);
    let keyword = |colour: &str| {
        styles_under(&ed.root)
            .iter()
            .any(|s| s == &format!("color:{colour}"))
    };
    assert!(keyword("#569cd6"), "Dark+ keyword blue");
    assert!(!keyword("#0000ff"));

    theme.set(EditorTheme::light());
    assert!(keyword("#0000ff"), "Light+ keyword blue");
    assert!(!keyword("#569cd6"), "no dark token left behind");
}
