//! Re-theming a model: a light/dark switch changes the colours its tokens
//! resolve to and nothing else.

use rinch_code_editor_model::{EditorModel, Highlighter, PlainHighlighter, Rgba, Theme};

fn theme(fg: &str) -> Theme {
    Theme::builder()
        .default_foreground(Rgba::from_hex(fg).unwrap())
        .build()
}

fn foreground(m: &mut EditorModel) -> Option<Rgba> {
    let tokens = m.line_tokens(0);
    let span = tokens.iter().next().expect("a non-empty line has a token");
    m.theme().color(span.metadata.foreground())
}

#[test]
fn set_theme_recolours_the_tokens() {
    let hl: Box<dyn Highlighter> = Box::new(PlainHighlighter::new(theme("#d4d4d4")));
    let mut m = EditorModel::from_text("plain", hl);
    assert_eq!(foreground(&mut m), Rgba::from_hex("#d4d4d4"));
    m.set_theme(theme("#000000"));
    assert_eq!(foreground(&mut m), Rgba::from_hex("#000000"));
}

#[test]
fn set_theme_leaves_the_document_alone() {
    let hl: Box<dyn Highlighter> = Box::new(PlainHighlighter::new(theme("#d4d4d4")));
    let mut m = EditorModel::from_text("ab", hl);
    m.set_cursor(2);
    m.insert("c");
    let version = m.version();
    m.set_theme(theme("#000000"));
    assert_eq!(m.text(), "abc");
    assert_eq!(m.version(), version, "a recolour is not an edit");
    assert_eq!(m.selections().primary().head, 3);
    assert!(m.undo().is_some(), "the history survives");
    assert_eq!(m.text(), "ab");
}
