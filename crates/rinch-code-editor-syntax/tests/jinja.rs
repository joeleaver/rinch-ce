#![cfg(feature = "lang-jinja")]
//! Jinja templates: the template's own syntax from the Jinja grammar, and the
//! HTML between its tags from an HTML parse across all of it at once (see the
//! crate's `ts::injection` module).

use rinch_code_editor_buffer::{Buffer, Change, Edit};
use rinch_code_editor_syntax::{
    Highlighter, LineTokens, Rgba, Style, Theme, TreeSitterHighlighter, languages,
};

const DEFAULT: Rgba = Rgba::rgb(0xAB, 0xB2, 0xBF);
const KEYWORD: Rgba = Rgba::rgb(0xC6, 0x78, 0xDD);
const TAG: Rgba = Rgba::rgb(0xE0, 0x6C, 0x75);
const ATTRIBUTE: Rgba = Rgba::rgb(0xD1, 0x9A, 0x66);
const STRING: Rgba = Rgba::rgb(0x98, 0xC3, 0x79);
const COMMENT: Rgba = Rgba::rgb(0x5C, 0x63, 0x70);
const PROPERTY: Rgba = Rgba::rgb(0x56, 0xB6, 0xC2);

fn theme() -> Theme {
    Theme::builder()
        .default_foreground(DEFAULT)
        .rule("keyword", Style::fg(KEYWORD))
        .rule("tag", Style::fg(TAG))
        .rule("attribute", Style::fg(ATTRIBUTE))
        .rule("string", Style::fg(STRING))
        .rule("comment", Style::fg(COMMENT))
        .rule("property", Style::fg(PROPERTY))
        .build()
}

fn highlighter_with(theme: Theme) -> TreeSitterHighlighter {
    let jinja = languages::by_name("jinja").expect("lang-jinja feature is on");
    TreeSitterHighlighter::for_language(jinja, theme)
        .expect("jinja and html grammars and queries should be valid")
}

fn highlighter() -> TreeSitterHighlighter {
    highlighter_with(theme())
}

fn tokens_of(h: &mut TreeSitterHighlighter, buffer: &Buffer) -> Vec<LineTokens> {
    let mut out = Vec::new();
    h.tokens(buffer, 0..buffer.len_lines(), &mut out);
    out
}

/// Each char of `line` with its foreground colour.
fn colours(h: &mut TreeSitterHighlighter, buffer: &Buffer, line: usize) -> Vec<(char, Rgba)> {
    let mut out = Vec::new();
    h.tokens(buffer, line..line + 1, &mut out);
    let start = buffer.line_start(line);
    let text: Vec<char> = buffer
        .slice(start..start + buffer.line_len(line))
        .chars()
        .collect();
    let mut chars = Vec::new();
    for span in out[0].iter() {
        let colour = h
            .theme()
            .color(span.metadata.foreground())
            .expect("every token has a colour");
        for &c in &text[span.start as usize..span.end as usize] {
            chars.push((c, colour));
        }
    }
    assert_eq!(chars.len(), text.len(), "tokens cover the whole line");
    chars
}

/// The colour of the `nth` (0-based) occurrence of `needle` on `line`,
/// asserting every char of it has that one colour.
fn colour_of(
    h: &mut TreeSitterHighlighter,
    buffer: &Buffer,
    line: usize,
    needle: &str,
    nth: usize,
) -> Rgba {
    let chars = colours(h, buffer, line);
    let text: String = chars.iter().map(|(c, _)| c).collect();
    let at = text
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("{needle:?} #{nth} not on line {line}: {text:?}"))
        .0;
    let from = text[..at].chars().count();
    let len = needle.chars().count();
    let colour = chars[from].1;
    for (c, got) in &chars[from..from + len] {
        assert_eq!(
            *got, colour,
            "{c:?} in {needle:?} is coloured unlike the rest of it, in {text:?}"
        );
    }
    colour
}

fn parsed(text: &str) -> (TreeSitterHighlighter, Buffer) {
    let buffer = Buffer::from_text(text);
    let mut h = highlighter();
    h.reset(&buffer);
    (h, buffer)
}

#[test]
fn template_files_are_jinja() {
    for path in ["page.j2", "base.jinja", "post.html.jinja2"] {
        assert_eq!(languages::by_path(path).map(|l| l.name), Some("jinja"));
    }
}

#[test]
fn the_html_between_tags_and_the_tags_themselves_both_highlight() {
    let (mut h, b) = parsed("<p class=\"lead\">{{ item.title }}</p>");
    assert_eq!(colour_of(&mut h, &b, 0, "p", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 0, "class", 0), ATTRIBUTE);
    assert_eq!(colour_of(&mut h, &b, 0, "lead", 0), STRING);
    assert_eq!(colour_of(&mut h, &b, 0, "{{", 0), KEYWORD);
    assert_eq!(colour_of(&mut h, &b, 0, "}}", 0), KEYWORD);
    assert_eq!(colour_of(&mut h, &b, 0, "title", 0), PROPERTY);
    assert_eq!(colour_of(&mut h, &b, 0, "p", 1), TAG, "the closing tag");
}

#[test]
fn html_split_by_a_tag_is_still_one_element() {
    // Apart, `<a href="` and `">x</a>` are broken fragments; together they are
    // an element whose attribute value spans the tag.
    let (mut h, b) = parsed("<a href=\"{{ url }}\">home</a>");
    assert_eq!(colour_of(&mut h, &b, 0, "a", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 0, "href", 0), ATTRIBUTE);
    assert_eq!(colour_of(&mut h, &b, 0, "home", 0), DEFAULT);
    assert_eq!(colour_of(&mut h, &b, 0, "a", 1), TAG, "and it closes");
}

#[test]
fn html_captures_stop_at_the_template_tags() {
    // The attribute value spans `{{ url }}`, but its string colour must not
    // leak onto the template's own text.
    let (mut h, b) = parsed("<a href=\"x{{ url }}y\">home</a>");
    assert_eq!(colour_of(&mut h, &b, 0, "x", 0), STRING);
    assert_eq!(colour_of(&mut h, &b, 0, "y", 0), STRING);
    assert_eq!(colour_of(&mut h, &b, 0, "url", 0), DEFAULT);
    assert_eq!(colour_of(&mut h, &b, 0, " ", 1), DEFAULT, "inside the tag");
}

#[test]
fn an_element_opened_and_closed_in_different_blocks_highlights_across_lines() {
    let text = "<ul>\n{% for p in posts %}\n  <li>{{ p.name }}</li>\n{% endfor %}\n</ul>\n";
    let (mut h, b) = parsed(text);
    assert_eq!(colour_of(&mut h, &b, 0, "ul", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 1, "for", 0), KEYWORD);
    assert_eq!(colour_of(&mut h, &b, 2, "li", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 2, "li", 1), TAG);
    assert_eq!(colour_of(&mut h, &b, 3, "endfor", 0), KEYWORD);
    assert_eq!(colour_of(&mut h, &b, 4, "ul", 0), TAG);
}

#[test]
fn raw_blocks_are_html_and_their_braces_are_not_template_syntax() {
    let text = "{% raw %}<b>{{ literally }}</b>{% endraw %}";
    let (mut h, b) = parsed(text);
    assert_eq!(colour_of(&mut h, &b, 0, "raw", 0), KEYWORD);
    assert_eq!(colour_of(&mut h, &b, 0, "b", 0), TAG);
    assert_eq!(
        colour_of(&mut h, &b, 0, "{{ literally }}", 0),
        DEFAULT,
        "output text, not an expression"
    );
    assert_eq!(colour_of(&mut h, &b, 0, "endraw", 0), KEYWORD);
}

#[test]
fn template_comments_are_comments_even_holding_html() {
    let (mut h, b) = parsed("<p>{# <b>not html</b> #}</p>");
    assert_eq!(colour_of(&mut h, &b, 0, "<b>not html</b>", 0), COMMENT);
    assert_eq!(colour_of(&mut h, &b, 0, "p", 1), TAG);
}

#[test]
fn a_template_with_no_text_between_tags_highlights_only_its_tags() {
    // No pieces at all, so no HTML anywhere: the string's `<b>` is Jinja
    // text, not a tag.
    let (mut h, b) = parsed("{% if user %}{{ \"<b>\" }}{% endif %}");
    assert_eq!(colour_of(&mut h, &b, 0, "if", 0), KEYWORD);
    assert_eq!(colour_of(&mut h, &b, 0, "\"<b>\"", 0), STRING);
    assert_eq!(colour_of(&mut h, &b, 0, "endif", 0), KEYWORD);
}

#[test]
fn a_half_typed_tag_still_highlights_the_html_around_it() {
    let (mut h, b) = parsed("<div class=\"a\">{% if </div>");
    assert_eq!(colour_of(&mut h, &b, 0, "div", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 0, "class", 0), ATTRIBUTE);
}

#[test]
fn incremental_reparse_matches_a_full_reparse() {
    let source =
        "<ul>\n{% for p in posts %}\n  <li class=\"x\">{{ p.name }}</li>\n{% endfor %}\n</ul>\n";
    let edits: Vec<Vec<Edit>> = vec![
        // Text added inside a piece.
        vec![Edit::insert(4, "<!-- list -->")],
        // A new tag splitting a piece in two.
        vec![Edit::insert(2, "{{ sep }}")],
        // A tag deleted, joining two pieces.
        vec![Edit::delete(2..11)],
        // A whole block removed: the pieces either side become one.
        vec![Edit::delete(5..28)],
        // Several at once, moving later points across lines.
        vec![
            Edit::insert(0, "{% extends \"base.j2\" %}\n"),
            Edit::insert(10, "\n<p>"),
            Edit::insert(20, "{% raw %}<i>{% endraw %}"),
        ],
        // Everything but one tag removed, then text typed back.
        vec![Edit::delete(0..30)],
        vec![Edit::insert(0, "<h1>hi</h1>")],
    ];

    let mut buffer = Buffer::from_text(source);
    let mut incremental = highlighter();
    incremental.reset(&buffer);
    for (step, edit_set) in edits.into_iter().enumerate() {
        let change = Change::apply(&mut buffer, edit_set);
        incremental.apply_change(&buffer, &change);
        let mut fresh = highlighter();
        fresh.reset(&buffer);
        assert_eq!(
            tokens_of(&mut incremental, &buffer),
            tokens_of(&mut fresh, &buffer),
            "step {step}: incremental tokens diverged from a full reparse\ntext was:\n{}",
            buffer.text()
        );
    }
}

#[test]
fn typing_a_template_character_by_character_matches_a_full_reparse() {
    let mut buffer = Buffer::from_text("");
    let mut incremental = highlighter();
    incremental.reset(&buffer);
    let typed = "<nav>{% for l in links %}<a href=\"{{ l.url }}\">{{ l.text }}</a>{% endfor %}</nav>\n{% raw %}<b>{{ x }}</b>{% endraw %}";
    for (at, ch) in typed.chars().enumerate() {
        let mut s = [0u8; 4];
        let change = Change::apply(
            &mut buffer,
            vec![Edit::insert(at, &*ch.encode_utf8(&mut s))],
        );
        incremental.apply_change(&buffer, &change);

        let mut fresh = highlighter();
        fresh.reset(&buffer);
        assert_eq!(
            tokens_of(&mut incremental, &buffer),
            tokens_of(&mut fresh, &buffer),
            "drifted after typing {:?}",
            buffer.text()
        );
    }
}

#[test]
fn changing_theme_restyles_the_html_too() {
    let (mut h, b) = parsed("<p>{{ x }}</p>");
    let other_tag = Rgba::rgb(0x01, 0x02, 0x03);
    h.set_theme(
        Theme::builder()
            .default_foreground(DEFAULT)
            .rule("keyword", Style::fg(KEYWORD))
            .rule("tag", Style::fg(other_tag))
            .build(),
    );
    assert_eq!(colour_of(&mut h, &b, 0, "p", 0), other_tag);
    assert_eq!(colour_of(&mut h, &b, 0, "{{", 0), KEYWORD);
}

#[test]
fn a_viewport_below_the_first_line_still_gets_html_colours() {
    // Captures are collected for the requested byte range only, from both
    // trees; an element whose start is above the viewport still colours the
    // closing tag inside it.
    let text = format!("<div>\n{}</div>\n", "{{ x }}\n".repeat(200));
    let (mut h, b) = parsed(&text);
    assert_eq!(colour_of(&mut h, &b, 201, "div", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 150, "{{", 0), KEYWORD);
}


#[test]
fn unregistered_injected_language_returns_an_error() {
    let mut config = *languages::by_name("jinja").expect("lang-jinja feature is on");
    let injection = config.injection.expect("jinja injects html");
    config.injection = Some(languages::CombinedInjection {
        language: "not-a-registered-language",
        ..injection
    });

    let err = TreeSitterHighlighter::for_language(&config, theme())
        .err()
        .expect("unknown injected language must fail");
    assert!(
        err.to_string().contains("not-a-registered-language"),
        "unexpected error: {err}"
    );
}
