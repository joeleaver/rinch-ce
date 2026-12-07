//! What a find query matches: plain text, case, whole words, regular
//! expressions, and the replacement templates of regex mode. The rules are
//! Monaco's (see the search module docs); each test names the one it pins.

use rinch_code_editor_model::{Buffer, SearchError, SearchQuery, Searcher};

fn query(pattern: &str) -> SearchQuery {
    SearchQuery {
        pattern: pattern.into(),
        ..SearchQuery::default()
    }
}

fn searcher(q: SearchQuery) -> Searcher {
    q.compile().expect("valid").expect("non-empty")
}

/// Every match of `q` in `text`, as the matched strings.
fn found(q: SearchQuery, text: &str) -> Vec<String> {
    let buffer = Buffer::from_text(text);
    let (ranges, capped) = searcher(q).find_all(text, usize::MAX);
    assert!(!capped);
    ranges.into_iter().map(|r| buffer.slice(r)).collect()
}

fn ranges(q: SearchQuery, text: &str) -> Vec<std::ops::Range<usize>> {
    searcher(q).find_all(text, usize::MAX).0
}

/// A char range, spelled so a one-match list reads as a list of ranges.
fn r(start: usize, end: usize) -> std::ops::Range<usize> {
    start..end
}

#[test]
fn an_empty_query_matches_nothing() {
    assert!(query("").compile().unwrap().is_none());
}

#[test]
fn plain_text_matches_literally_and_folds_case_by_default() {
    assert_eq!(found(query("a.b"), "a.b axb A.B"), ["a.b", "A.B"]);
}

#[test]
fn match_case_keeps_letter_case() {
    let q = SearchQuery {
        match_case: true,
        ..query("Foo")
    };
    assert_eq!(found(q, "foo Foo FOO"), ["Foo"]);
}

#[test]
fn case_folding_is_unicode_aware() {
    // Simple case folding, char for char: `ẞ` folds to `ß`, but `SS` is two
    // chars and is not `ß` (nor is it in Monaco, which uses JS `/i`).
    assert_eq!(
        found(query("straße"), "STRASSE Straße STRAẞE"),
        ["Straße", "STRAẞE"]
    );
}

#[test]
fn matches_are_char_ranges_not_bytes() {
    // "é" and "😀" are several bytes each: the range must count chars.
    assert_eq!(ranges(query("x"), "é😀x"), [r(2, 3)]);
}

#[test]
fn matches_do_not_overlap() {
    assert_eq!(ranges(query("aa"), "aaaa"), [0..2, 2..4]);
}

#[test]
fn whole_word_rejects_matches_inside_words() {
    let q = SearchQuery {
        whole_word: true,
        ..query("foo")
    };
    assert_eq!(
        ranges(q, "foo food afoo foo.bar (foo)\nfoo"),
        [0..3, 14..17, 23..26, 28..31]
    );
}

#[test]
fn whole_word_accepts_a_match_that_brings_its_own_separator() {
    // Monaco: a match starting with a separator is a word start whatever
    // precedes it, so `.foo` is found in `a.foo` but not in `a.food`.
    let q = SearchQuery {
        whole_word: true,
        ..query(".foo")
    };
    assert_eq!(found(q, "a.foo a.food"), [".foo"]);
}

#[test]
fn a_rejected_whole_word_match_does_not_hide_a_valid_one_inside_it() {
    // `aa` at 0 is rejected (an `a` follows), and so is `aa` at 1 (an `a`
    // precedes): only the standalone one is a whole word.
    let q = SearchQuery {
        whole_word: true,
        ..query("aa")
    };
    assert_eq!(ranges(q.clone(), "aaa aa"), [r(4, 6)]);
    // A regex whose first candidate (`xfoo` at 1) is rejected, while a
    // later start inside the same run would also fail: the next word fits.
    let q = SearchQuery {
        whole_word: true,
        regex: true,
        ..query("x?foo")
    };
    assert_eq!(found(q, "xxfoo foo"), ["foo"]);
}

#[test]
fn a_regex_uses_regex_syntax() {
    let q = SearchQuery {
        regex: true,
        ..query(r"\d+")
    };
    assert_eq!(found(q, "a1 b22 c333"), ["1", "22", "333"]);
}

#[test]
fn a_regex_anchors_at_every_line_and_handles_crlf() {
    let q = SearchQuery {
        regex: true,
        ..query("^b.*$")
    };
    assert_eq!(found(q, "a\r\nbcd\r\nbe\n"), ["bcd", "be"]);
}

#[test]
fn a_regex_can_span_lines() {
    let q = SearchQuery {
        regex: true,
        ..query(r"a\nb")
    };
    assert_eq!(ranges(q, "a\nb a\nc"), [r(0, 3)]);
}

#[test]
fn an_empty_regex_match_does_not_loop_forever() {
    let q = SearchQuery {
        regex: true,
        ..query("x*")
    };
    // An empty match at every char boundary, and "xx" once.
    assert_eq!(ranges(q, "axxé"), [0..0, 1..3, 3..3, 4..4]);
}

#[test]
fn an_invalid_regex_says_why() {
    let q = SearchQuery {
        regex: true,
        ..query("(a")
    };
    match q.compile() {
        Err(SearchError::InvalidRegex(why)) => assert!(!why.is_empty()),
        other => panic!("expected an error, got {other:?}"),
    }
    // The same text is fine as plain text.
    assert_eq!(found(query("(a"), "(a"), ["(a"]);
}

#[test]
fn find_from_and_find_last_before_take_char_offsets() {
    let text = "é foo é foo";
    let buffer = Buffer::from_text(text);
    let s = searcher(query("foo"));
    assert_eq!(s.find_from(text, &buffer, 0), Some(2..5));
    assert_eq!(s.find_from(text, &buffer, 3), Some(8..11));
    assert_eq!(s.find_from(text, &buffer, 9), None);
    assert_eq!(s.find_last_before(text, &buffer, 11), Some(8..11));
    assert_eq!(s.find_last_before(text, &buffer, 10), Some(2..5));
    assert_eq!(s.find_last_before(text, &buffer, 4), None);
}

// ---- replacement ----------------------------------------------------------

fn replace_all(q: SearchQuery, text: &str, template: &str) -> String {
    let buffer = Buffer::from_text(text);
    let mut out = text.to_string();
    let reps = searcher(q).replacements(text, template);
    for (range, rep) in reps.into_iter().rev() {
        let start = buffer.rope().char_to_byte(range.start);
        let end = buffer.rope().char_to_byte(range.end);
        out.replace_range(start..end, &rep);
    }
    out
}

#[test]
fn a_plain_replacement_is_inserted_verbatim() {
    assert_eq!(replace_all(query("a"), "a-a", r"$1\n$$"), r"$1\n$$-$1\n$$");
}

#[test]
fn a_regex_replacement_expands_groups() {
    let q = SearchQuery {
        regex: true,
        ..query(r"(\w+)=(\w+)")
    };
    assert_eq!(replace_all(q, "a=1 b=2", "$2=$1"), "1=a 2=b");
}

#[test]
fn whole_match_dollar_escapes_and_backslash_escapes() {
    let q = SearchQuery {
        regex: true,
        ..query("b+")
    };
    assert_eq!(
        replace_all(q, "abbc", r"[$&|$0|$$|\t|\\|\n]"),
        "a[bb|bb|$|\t|\\|\n]c"
    );
}

#[test]
fn a_two_digit_group_is_used_only_when_it_exists() {
    let q = SearchQuery {
        regex: true,
        ..query("(a)")
    };
    // There is no group 10, so `$10` is group 1 then a literal 0.
    assert_eq!(replace_all(q.clone(), "a", "$10"), "a0");
    // There is no group 2 at all: literal text.
    assert_eq!(replace_all(q, "a", "$2"), "$2");
    let eleven = format!("{}(k)", "(.)".repeat(10));
    let q = SearchQuery {
        regex: true,
        ..query(&eleven)
    };
    assert_eq!(replace_all(q, "abcdefghijk", "$11$1"), "ka");
}

#[test]
fn a_group_that_did_not_take_part_is_empty() {
    let q = SearchQuery {
        regex: true,
        ..query("(x)?b")
    };
    assert_eq!(replace_all(q, "b xb", "[$1]"), "[] [x]");
}

#[test]
fn replacement_at_checks_the_match_is_still_there() {
    let text = "foo bar";
    let buffer = Buffer::from_text(text);
    let s = searcher(query("foo"));
    assert_eq!(
        s.replacement_at(text, &buffer, 0..3, "x").as_deref(),
        Some("x")
    );
    assert_eq!(s.replacement_at(text, &buffer, 4..7, "x"), None);
    assert_eq!(s.replacement_at(text, &buffer, 0..2, "x"), None);
    assert_eq!(s.replacement_at(text, &buffer, 5..90, "x"), None);
}
