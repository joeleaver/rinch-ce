//! Searching a document: what a find query means, and where it matches.
//!
//! A [`SearchQuery`] is the four inputs of Monaco's find widget — the text,
//! and the *match case*, *whole word* and *regular expression* toggles.
//! [`SearchQuery::compile`] turns it into a [`Searcher`], which finds matches
//! as **char** ranges, the offsets every other part of the editor speaks.
//!
//! Matching follows Monaco's rules, so the editor finds what a VS Code user
//! expects it to:
//!
//! - **Plain text** matches literally; *match case* off folds case
//!   (Unicode-aware, not just ASCII).
//! - **A regular expression** is Rust's [`regex`] syntax, which agrees with
//!   JavaScript's on everything a search box is used for, and is compiled
//!   multi-line: `^` and `$` match at every line start and end, and `$` stops
//!   before a `\r\n` as well as a `\n`. A pattern may span lines (`a\nb`).
//! - **Whole word** accepts a match only where it does not continue a word on
//!   either side: the character before it (and after it) must be a word
//!   separator, a line break, or the edge of the document — *or* the match
//!   itself must begin (end) with a separator, so that searching `.foo` as a
//!   whole word still finds `a.foo`. That is Monaco's `isValidMatch`, with
//!   its default `editor.wordSeparators`. A rejected candidate does not hide a
//!   valid one inside it: searching resumes one character later.
//!
//! The regex engine needs one contiguous `&str`, so a search reads the whole
//! document out of the rope. [`crate::FindState`] keeps that copy between
//! searches of an unchanged document.

use std::ops::Range;

use regex::{Captures, Regex, RegexBuilder};
use rinch_code_editor_buffer::Buffer;

/// Monaco's default `editor.wordSeparators`. Any character outside this set
/// that is not whitespace counts as part of a word.
const WORD_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

/// What to search for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    /// The text typed into the search box.
    pub pattern: String,
    /// Match letter case exactly. Off, `Foo` finds `foo` and `FOO` too.
    pub match_case: bool,
    /// Only matches that are whole words (see the module docs for the rule).
    pub whole_word: bool,
    /// `pattern` is a regular expression rather than literal text.
    pub regex: bool,
}

/// Why a query cannot be searched for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    /// The pattern is not a valid regular expression; the message says why.
    InvalidRegex(String),
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRegex(why) => write!(f, "invalid regular expression: {why}"),
        }
    }
}

impl std::error::Error for SearchError {}

impl SearchQuery {
    /// Compile the query. `Ok(None)` for an empty pattern, which matches
    /// nothing (an empty search box finds nothing, as in every editor).
    pub fn compile(&self) -> Result<Option<Searcher>, SearchError> {
        if self.pattern.is_empty() {
            return Ok(None);
        }
        let source = if self.regex {
            self.pattern.clone()
        } else {
            regex::escape(&self.pattern)
        };
        let regex = RegexBuilder::new(&source)
            .case_insensitive(!self.match_case)
            .multi_line(true)
            .crlf(true)
            .build()
            .map_err(|e| SearchError::InvalidRegex(e.to_string()))?;
        Ok(Some(Searcher {
            regex,
            whole_word: self.whole_word,
            expand: self.regex,
        }))
    }
}

/// A compiled query, ready to search a document. See the module docs for
/// what it matches.
#[derive(Debug, Clone)]
pub struct Searcher {
    regex: Regex,
    whole_word: bool,
    /// Replacement text is a template (`$1`, `\n`, …) only in regex mode;
    /// otherwise it is inserted exactly as typed.
    expand: bool,
}

impl Searcher {
    /// Every match in `text`, in document order, as char ranges — at most
    /// `limit` of them. The `bool` is true when the limit cut the list short.
    pub fn find_all(&self, text: &str, limit: usize) -> (Vec<Range<usize>>, bool) {
        let mut out = Vec::new();
        let mut chars = CharCounter::new(text);
        let mut from = 0;
        while let Some(m) = self.next_match(text, from) {
            if out.len() == limit {
                return (out, true);
            }
            from = resume_after(text, &m);
            out.push(chars.convert(m));
        }
        (out, false)
    }

    /// The first match whose start is at or after char offset `from`, or
    /// `None` if there is none before the end of the document.
    pub fn find_from(&self, text: &str, buffer: &Buffer, from: usize) -> Option<Range<usize>> {
        let rope = buffer.rope();
        let m = self.next_match(text, rope.char_to_byte(from.min(rope.len_chars())))?;
        Some(rope.byte_to_char(m.start)..rope.byte_to_char(m.end))
    }

    /// The last match that ends at or before char offset `before`, or `None`.
    pub fn find_last_before(
        &self,
        text: &str,
        buffer: &Buffer,
        before: usize,
    ) -> Option<Range<usize>> {
        self.find_last_before_except(text, buffer, before, None)
    }

    /// [`find_last_before`](Self::find_last_before), passing over the match
    /// that is exactly char range `except` — the empty match a caret already
    /// sits on, so stepping back reaches the one before it, even one that
    /// ends at the caret.
    pub fn find_last_before_except(
        &self,
        text: &str,
        buffer: &Buffer,
        before: usize,
        except: Option<Range<usize>>,
    ) -> Option<Range<usize>> {
        let rope = buffer.rope();
        let limit = rope.char_to_byte(before.min(rope.len_chars()));
        let except = except.map(|r| rope.char_to_byte(r.start)..rope.char_to_byte(r.end));
        let mut last = None;
        let mut from = 0;
        while let Some(m) = self.next_match(text, from) {
            if m.end > limit {
                break;
            }
            from = resume_after(text, &m);
            if except.as_ref() != Some(&m) {
                last = Some(m);
            }
        }
        last.map(|m| rope.byte_to_char(m.start)..rope.byte_to_char(m.end))
    }

    /// What `template` replaces the match at char range `at` with — `None`
    /// if this query does not match exactly there (the document moved since
    /// the match was found). In regex mode the template is expanded against
    /// the match's groups (see [`ReplaceTemplate`]); otherwise it is the
    /// replacement verbatim.
    pub fn replacement_at(
        &self,
        text: &str,
        buffer: &Buffer,
        at: Range<usize>,
        template: &str,
    ) -> Option<String> {
        let rope = buffer.rope();
        if at.end > rope.len_chars() {
            return None;
        }
        let bytes = rope.char_to_byte(at.start)..rope.char_to_byte(at.end);
        let m = self.next_match(text, bytes.start)?;
        if m != bytes {
            return None;
        }
        Some(self.expand_at(text, &m, template))
    }

    /// Every match in `text` paired with its replacement, in document
    /// order, with no limit — what *replace all* applies.
    pub fn replacements(&self, text: &str, template: &str) -> Vec<(Range<usize>, String)> {
        let mut out = Vec::new();
        let mut chars = CharCounter::new(text);
        let mut from = 0;
        let parsed = self.expand.then(|| ReplaceTemplate::parse(template));
        while let Some(m) = self.next_match(text, from) {
            from = resume_after(text, &m);
            let replacement = match &parsed {
                Some(t) => t.expand(&self.captures_of(text, &m)),
                None => template.to_string(),
            };
            out.push((chars.convert(m), replacement));
        }
        out
    }

    fn expand_at(&self, text: &str, m: &Range<usize>, template: &str) -> String {
        if self.expand {
            ReplaceTemplate::parse(template).expand(&self.captures_of(text, m))
        } else {
            template.to_string()
        }
    }

    /// The groups of the match at byte range `m`, which [`Self::next_match`]
    /// found: searching again from its start finds it again, since a match
    /// depends only on the text and where the search starts.
    fn captures_of<'t>(&self, text: &'t str, m: &Range<usize>) -> Captures<'t> {
        self.regex
            .captures_at(text, m.start)
            .expect("a match found from this offset is found again from it")
    }

    /// The first acceptable match at or after byte `from`, as a byte range.
    fn next_match(&self, text: &str, mut from: usize) -> Option<Range<usize>> {
        loop {
            if from > text.len() {
                return None;
            }
            let m = self.regex.find_at(text, from)?.range();
            if !self.whole_word || is_whole_word(text, &m) {
                return Some(m);
            }
            // Rejected: a valid match may still start inside this one, so
            // resume one character on rather than after it.
            from = next_boundary(text, m.start);
        }
    }
}

/// Where the search after match `m` resumes: its end, or one character on
/// for an empty match, which would otherwise be found again forever.
fn resume_after(text: &str, m: &Range<usize>) -> usize {
    if m.is_empty() {
        next_boundary(text, m.end)
    } else {
        m.end
    }
}

/// The byte offset of the char after the one at `at`; past the end for the
/// end of the text, which stops the search.
fn next_boundary(text: &str, at: usize) -> usize {
    text[at..]
        .chars()
        .next()
        .map_or(text.len() + 1, |c| at + c.len_utf8())
}

fn is_separator(c: char) -> bool {
    c.is_whitespace() || WORD_SEPARATORS.contains(c)
}

/// Monaco's `isValidMatch` for whole-word search: each side of the match is
/// a boundary if it is the document's edge, if the character beyond it is a
/// separator or line break, or if the match's own character on that side is
/// a separator.
fn is_whole_word(text: &str, m: &Range<usize>) -> bool {
    let before = text[..m.start].chars().next_back();
    let after = text[m.end..].chars().next();
    let first = text[m.clone()].chars().next();
    let last = text[m.clone()].chars().next_back();
    let left = before.is_none_or(is_separator) || first.is_some_and(is_separator);
    let right = after.is_none_or(is_separator) || last.is_some_and(is_separator);
    left && right
}

/// Turns ascending byte offsets into char offsets in one pass over the text.
struct CharCounter<'t> {
    text: &'t str,
    byte: usize,
    chars: usize,
}

impl<'t> CharCounter<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            text,
            byte: 0,
            chars: 0,
        }
    }

    /// `m` must not start before the end of the previous range converted.
    fn convert(&mut self, m: Range<usize>) -> Range<usize> {
        let start = self.advance(m.start);
        let end = self.advance(m.end);
        start..end
    }

    fn advance(&mut self, to: usize) -> usize {
        self.chars += self.text[self.byte..to].chars().count();
        self.byte = to;
        self.chars
    }
}

/// A regex-mode replacement, parsed: Monaco's template syntax.
///
/// - `$1` … `$99` — a numbered group (two digits when that group exists,
///   else one); a group that did not take part in the match is empty.
/// - `$&` and `$0` — the whole match.
/// - `$$` — a literal `$`.
/// - `\n`, `\t` — a line break, a tab; `\\` — a backslash.
///
/// Anything else, including `$` before a group the pattern does not have, is
/// literal text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceTemplate {
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    /// A group number; 0 is the whole match.
    Group(usize),
    /// `$` and digits naming a group the match may not have: the group if it
    /// exists when expanded, else the digits as typed. Kept unresolved because
    /// parsing does not know the pattern.
    MaybeGroup {
        tens: usize,
        ones: Option<usize>,
    },
}

impl ReplaceTemplate {
    pub fn parse(template: &str) -> Self {
        let mut pieces = Vec::new();
        let mut text = String::new();
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            match (c, chars.peek().copied()) {
                ('$', Some('$')) => {
                    chars.next();
                    text.push('$');
                }
                ('$', Some('&')) => {
                    chars.next();
                    flush(&mut text, &mut pieces);
                    pieces.push(Piece::Group(0));
                }
                ('$', Some(d)) if d.is_ascii_digit() => {
                    chars.next();
                    let tens = d.to_digit(10).expect("an ascii digit") as usize;
                    let ones = chars
                        .peek()
                        .and_then(|c| c.to_digit(10))
                        .map(|d| d as usize);
                    if ones.is_some() {
                        chars.next();
                    }
                    flush(&mut text, &mut pieces);
                    pieces.push(Piece::MaybeGroup { tens, ones });
                }
                ('\\', Some('n')) => {
                    chars.next();
                    text.push('\n');
                }
                ('\\', Some('t')) => {
                    chars.next();
                    text.push('\t');
                }
                ('\\', Some('\\')) => {
                    chars.next();
                    text.push('\\');
                }
                (c, _) => text.push(c),
            }
        }
        flush(&mut text, &mut pieces);
        Self { pieces }
    }

    /// The replacement for one match.
    pub fn expand(&self, caps: &Captures<'_>) -> String {
        let group = |n: usize| caps.get(n).map_or("", |m| m.as_str());
        let mut out = String::new();
        for piece in &self.pieces {
            match *piece {
                Piece::Text(ref t) => out.push_str(t),
                Piece::Group(n) => out.push_str(group(n)),
                Piece::MaybeGroup { tens, ones } => {
                    let exists = |n: usize| n < caps.len();
                    match ones {
                        Some(o) if exists(tens * 10 + o) => out.push_str(group(tens * 10 + o)),
                        _ if exists(tens) => {
                            out.push_str(group(tens));
                            if let Some(o) = ones {
                                out.push(char::from_digit(o as u32, 10).expect("a digit"));
                            }
                        }
                        _ => {
                            out.push('$');
                            out.push(char::from_digit(tens as u32, 10).expect("a digit"));
                            if let Some(o) = ones {
                                out.push(char::from_digit(o as u32, 10).expect("a digit"));
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

fn flush(text: &mut String, pieces: &mut Vec<Piece>) {
    if !text.is_empty() {
        pieces.push(Piece::Text(std::mem::take(text)));
    }
}
