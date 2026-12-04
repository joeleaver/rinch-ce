//! The theme and the choice of highlighter.
//!
//! [`make_highlighter`] is where a `language:` prop becomes a real syntax
//! backend. When the named grammar was compiled in — via a `lang-*` feature that
//! forwards down through the model to the syntax crate — it builds a
//! tree-sitter highlighter; otherwise, or when no language is set, it falls back
//! to plain text so the editor always opens. There is no runtime grammar
//! loading: the set of languages is a compile-time decision the consuming app
//! makes in its manifest.
//!
//! The token colours come from the `theme` prop ([`crate::EditorTheme`]) and
//! can be switched at runtime without rebuilding the highlighter; see
//! [`mod@crate::theme`].

use rinch_code_editor_model::{Highlighter, PlainHighlighter, Theme};

/// Build the highlighter for `language`, coloured by `theme`: tree-sitter when
/// that grammar was compiled in, plain text otherwise (with a note on stderr
/// saying why, since a missing grammar is a packaging mistake).
#[cfg(feature = "tree-sitter")]
pub(crate) fn make_highlighter(language: &str, theme: Theme) -> Box<dyn Highlighter> {
    use rinch_code_editor_model::{TreeSitterHighlighter, languages};

    if !language.is_empty() {
        match languages::by_name(language) {
            Some(config) => match TreeSitterHighlighter::for_language(config, theme.clone()) {
                Ok(h) => return Box::new(h),
                Err(e) => {
                    // A grammar/query mismatch is a packaging bug, not anything a
                    // user did; surface it and open in plain text rather than fail.
                    eprintln!(
                        "rinch-code-editor: highlighter for {language:?} failed: {e}; \
                         falling back to plain text"
                    );
                }
            },
            None => eprintln!(
                "rinch-code-editor: language {language:?} is not compiled in \
                 (missing its lang-* feature); falling back to plain text"
            ),
        }
    }
    Box::new(PlainHighlighter::new(theme))
}

/// Plain text only: no grammar was compiled in, so `language` cannot be honoured.
#[cfg(not(feature = "tree-sitter"))]
pub(crate) fn make_highlighter(_language: &str, theme: Theme) -> Box<dyn Highlighter> {
    Box::new(PlainHighlighter::new(theme))
}
