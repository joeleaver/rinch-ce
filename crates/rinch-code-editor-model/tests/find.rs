//! The find widget's operations over a document: navigation that wraps, the
//! "3 of 12" count, replace, and replace all as one undo step.

use rinch_code_editor_model::{
    EditorModel, FindState, FindStatus, Highlighter, SearchQuery, Selection, Selections, Theme,
};
use rinch_code_editor_syntax::PlainHighlighter;

fn model(text: &str) -> EditorModel {
    let theme = Theme::builder().build();
    let hl: Box<dyn Highlighter> = Box::new(PlainHighlighter::new(theme));
    EditorModel::from_text(text, hl)
}

fn find(pattern: &str) -> FindState {
    let mut f = FindState::new();
    f.set_query(SearchQuery {
        pattern: pattern.into(),
        ..SearchQuery::default()
    });
    f
}

fn regex(pattern: &str) -> FindState {
    let mut f = FindState::new();
    f.set_query(SearchQuery {
        pattern: pattern.into(),
        regex: true,
        ..SearchQuery::default()
    });
    f
}

fn selected(m: &EditorModel) -> std::ops::Range<usize> {
    m.selections().primary().range()
}

/// A char range, spelled so a one-match list reads as a list of ranges.
fn r(start: usize, end: usize) -> std::ops::Range<usize> {
    start..end
}

#[test]
fn next_selects_the_match_after_the_caret_and_wraps() {
    let mut m = model("ab ab ab");
    let mut f = find("ab");
    m.set_cursor(1);
    assert_eq!(f.select_next(&mut m), Some(3..5));
    assert_eq!(selected(&m), 3..5);
    assert_eq!(f.select_next(&mut m), Some(6..8));
    assert_eq!(f.select_next(&mut m), Some(0..2), "wraps to the top");
}

#[test]
fn previous_selects_the_match_before_the_selection_and_wraps() {
    let mut m = model("ab ab ab");
    let mut f = find("ab");
    m.set_cursor(4);
    assert_eq!(f.select_prev(&mut m), Some(0..2));
    assert_eq!(f.select_prev(&mut m), Some(6..8), "wraps to the bottom");
    assert_eq!(f.select_prev(&mut m), Some(3..5));
}

#[test]
fn navigation_steps_past_an_empty_match_at_the_caret() {
    let mut m = model("a\nb\nc");
    let mut f = regex("^");
    m.set_cursor(0);
    assert_eq!(f.select_next(&mut m), Some(2..2));
    assert_eq!(f.select_next(&mut m), Some(4..4));
    assert_eq!(f.select_next(&mut m), Some(0..0));
    assert_eq!(f.select_prev(&mut m), Some(4..4));
    assert_eq!(f.select_prev(&mut m), Some(2..2));
}

#[test]
fn no_match_leaves_the_selection_alone() {
    let mut m = model("abc");
    let mut f = find("z");
    m.set_cursor(2);
    assert_eq!(f.select_next(&mut m), None);
    assert_eq!(selected(&m), 2..2);
    assert_eq!(f.status(&m), FindStatus::NoResults);
}

#[test]
fn the_count_names_the_selected_match() {
    let mut m = model("x x x");
    let mut f = find("x");
    m.set_cursor(0);
    assert_eq!(
        f.status(&m),
        FindStatus::Results {
            current: None,
            total: 3,
            capped: false
        }
    );
    f.select_next(&mut m);
    f.select_next(&mut m);
    assert_eq!(
        f.status(&m),
        FindStatus::Results {
            current: Some(2),
            total: 3,
            capped: false
        }
    );
}

#[test]
fn the_count_says_when_nothing_is_typed_or_the_regex_is_bad() {
    let m = model("x");
    assert_eq!(FindState::new().status(&m), FindStatus::Empty);
    assert!(matches!(regex("[").status(&m), FindStatus::Invalid(_)));
    assert!(regex("[").error().is_some());
}

#[test]
fn matches_follow_edits_to_the_document() {
    let mut m = model("cat");
    let mut f = find("cat");
    assert_eq!(f.matches(&m), [r(0, 3)]);
    m.set_cursor(3);
    m.insert(" cat");
    assert_eq!(f.matches(&m), [0..3, 4..7]);
}

#[test]
fn invalidate_forgets_a_different_documents_matches() {
    // Two fresh models are both at version 0: only invalidate tells them apart.
    let a = model("cat");
    let b = model("dog cat");
    let mut f = find("cat");
    assert_eq!(f.matches(&a), [r(0, 3)]);
    f.invalidate();
    assert_eq!(f.matches(&b), [r(4, 7)]);
}

#[test]
fn the_highlight_list_is_capped_but_navigation_is_not() {
    let n = rinch_code_editor_model::MAX_MATCHES + 5;
    let mut m = model(&"x".repeat(n));
    let mut f = find("x");
    assert_eq!(f.matches(&m).len(), rinch_code_editor_model::MAX_MATCHES);
    assert!(matches!(
        f.status(&m),
        FindStatus::Results { capped: true, .. }
    ));
    m.set_cursor(n - 1);
    assert_eq!(f.select_next(&mut m), Some(n - 1..n));
}

#[test]
fn select_from_finds_the_first_match_at_or_after_an_offset() {
    let mut m = model("ab ab");
    let mut f = find("ab");
    assert_eq!(f.select_from(&mut m, 3), Some(3..5));
    assert_eq!(f.select_from(&mut m, 4), Some(0..2), "wraps");
}

// ---- replace ---------------------------------------------------------------

#[test]
fn replace_first_selects_then_replaces_the_selected_match() {
    let mut m = model("a cat, a cat");
    let mut f = find("cat");
    m.set_cursor(0);
    // The selection is not a match: the first press only finds one.
    assert!(f.replace(&mut m, "dog").is_none());
    assert_eq!(selected(&m), 2..5);
    assert!(f.replace(&mut m, "dog").is_some());
    assert_eq!(m.text(), "a dog, a cat");
    assert_eq!(selected(&m), 9..12, "moves on to the next match");
}

#[test]
fn replace_never_searches_inside_its_own_replacement() {
    let mut m = model("a a");
    let mut f = find("a");
    f.select_next(&mut m);
    assert_eq!(selected(&m), 0..1);
    f.replace(&mut m, "aa");
    assert_eq!(m.text(), "aa a");
    assert_eq!(selected(&m), 3..4);
}

#[test]
fn replace_expands_regex_groups() {
    let mut m = model("key=value");
    let mut f = regex(r"(\w+)=(\w+)");
    f.select_next(&mut m);
    f.replace(&mut m, "$2=$1");
    assert_eq!(m.text(), "value=key");
}

#[test]
fn replace_all_is_one_undo_step() {
    let mut m = model("one fish two fish red fish");
    let mut f = find("fish");
    m.set_cursor(0);
    m.insert(">");
    let (_, count) = f.replace_all(&mut m, "cat").expect("replaced");
    assert_eq!(count, 3);
    assert_eq!(m.text(), ">one cat two cat red cat");
    m.undo();
    assert_eq!(
        m.text(),
        ">one fish two fish red fish",
        "one undo restores every match"
    );
    m.redo();
    assert_eq!(m.text(), ">one cat two cat red cat");
    m.undo();
    m.undo();
    assert_eq!(
        m.text(),
        "one fish two fish red fish",
        "the typing before was its own step"
    );
}

#[test]
fn replace_all_reaches_past_the_highlight_cap() {
    let n = rinch_code_editor_model::MAX_MATCHES + 5;
    let mut m = model(&"x".repeat(n));
    let mut f = find("x");
    let (_, count) = f.replace_all(&mut m, "y").expect("replaced");
    assert_eq!(count, n);
    assert_eq!(m.text(), "y".repeat(n));
}

#[test]
fn replace_all_keeps_carets_where_they_were() {
    let mut m = model("ab ab ab");
    let mut f = find("ab");
    // A caret between two matches and a selection that is exactly one.
    m.set_selections(Selections::new(
        vec![Selection::cursor(2), Selection::new(5, 3)],
        1,
    ));
    f.replace_all(&mut m, "xyz");
    assert_eq!(m.text(), "xyz xyz xyz");
    let sels: Vec<_> = m.selections().iter().copied().collect();
    assert_eq!(sels, [Selection::cursor(3), Selection::new(7, 4)]);
}

#[test]
fn replace_is_refused_when_read_only() {
    let mut m = model("cat cat");
    m.set_read_only(true);
    let mut f = find("cat");
    assert!(f.replace_all(&mut m, "dog").is_none());
    f.select_next(&mut m);
    assert!(f.replace(&mut m, "dog").is_none());
    assert_eq!(m.text(), "cat cat");
}

#[test]
fn next_wraps_from_an_empty_match_at_the_end_of_the_document() {
    let mut m = model("a\nb");
    let mut f = regex("$");
    m.set_cursor(3);
    assert_eq!(
        f.select_next(&mut m),
        Some(1..1),
        "wraps, not stuck at 3..3"
    );
}

#[test]
fn previous_reaches_a_match_that_ends_at_an_empty_match_caret() {
    let mut m = model("abb");
    let mut f = regex("b*");
    m.set_cursor(3);
    assert_eq!(f.select_prev(&mut m), Some(1..3));
    assert_eq!(f.select_prev(&mut m), Some(0..0));
}

#[test]
fn replace_all_leaves_a_caret_a_caret() {
    let mut m = model("ab\ncd");
    let mut f = regex("^");
    m.set_cursor(3);
    f.replace_all(&mut m, "// ");
    assert_eq!(m.text(), "// ab\n// cd");
    assert_eq!(selected(&m), 9..9, "after the text inserted at it");
}

#[test]
fn both_directions_find_a_lone_empty_match_at_the_caret() {
    let mut m = model("ab");
    let mut f = regex("^");
    m.set_cursor(0);
    assert_eq!(f.select_next(&mut m), Some(0..0));
    assert_eq!(f.select_prev(&mut m), Some(0..0));
}
