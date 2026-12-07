#![cfg(feature = "lang-xml")]
//! XML, and the formats written in it — SVG above all, which is why the
//! grammar is here: an SVG asset is the one non-template text file a web theme
//! commonly carries that no other bundled grammar can read.

use rinch_code_editor_buffer::{Buffer, Change, Edit};
use rinch_code_editor_syntax::{
    Highlighter, LineTokens, Rgba, Style, Theme, TreeSitterHighlighter, languages,
};

const DEFAULT: Rgba = Rgba::rgb(0xAB, 0xB2, 0xBF);
const KEYWORD: Rgba = Rgba::rgb(0xC6, 0x78, 0xDD);
const TAG: Rgba = Rgba::rgb(0xE0, 0x6C, 0x75);
const STRING: Rgba = Rgba::rgb(0x98, 0xC3, 0x79);
const COMMENT: Rgba = Rgba::rgb(0x5C, 0x63, 0x70);
const PROPERTY: Rgba = Rgba::rgb(0x56, 0xB6, 0xC2);
const CONSTANT: Rgba = Rgba::rgb(0xD1, 0x9A, 0x66);

fn theme() -> Theme {
    Theme::builder()
        .default_foreground(DEFAULT)
        .rule("keyword", Style::fg(KEYWORD))
        .rule("tag", Style::fg(TAG))
        .rule("string", Style::fg(STRING))
        .rule("comment", Style::fg(COMMENT))
        .rule("property", Style::fg(PROPERTY))
        .rule("constant", Style::fg(CONSTANT))
        .build()
}

fn highlighter() -> TreeSitterHighlighter {
    let xml = languages::by_name("xml").expect("lang-xml feature is on");
    TreeSitterHighlighter::for_language(xml, theme())
        .expect("the xml grammar and its query should be valid")
}

fn parsed(text: &str) -> (TreeSitterHighlighter, Buffer) {
    let buffer = Buffer::from_text(text);
    let mut h = highlighter();
    h.reset(&buffer);
    (h, buffer)
}

fn tokens_of(h: &mut TreeSitterHighlighter, buffer: &Buffer) -> Vec<LineTokens> {
    let mut out = Vec::new();
    h.tokens(buffer, 0..buffer.len_lines(), &mut out);
    out
}

/// The colour of the `nth` (0-based) occurrence of `needle` on `line`,
/// asserting every char of it has that one colour.
fn colour_of(
    h: &mut TreeSitterHighlighter,
    b: &Buffer,
    line: usize,
    needle: &str,
    nth: usize,
) -> Rgba {
    let mut out = Vec::new();
    h.tokens(b, line..line + 1, &mut out);
    let start = b.line_start(line);
    let text: Vec<char> = b.slice(start..start + b.line_len(line)).chars().collect();
    let mut chars = Vec::new();
    for span in out[0].iter() {
        let colour = h
            .theme()
            .color(span.metadata.foreground())
            .expect("every token has a colour");
        for _ in span.start..span.end {
            chars.push(colour);
        }
    }
    assert_eq!(chars.len(), text.len(), "tokens cover the whole line");

    let line_text: String = text.iter().collect();
    let at = line_text
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("{needle:?} #{nth} not on line {line}: {line_text:?}"))
        .0;
    let from = line_text[..at].chars().count();
    let len = needle.chars().count();
    let colour = chars[from];
    for (i, got) in chars[from..from + len].iter().enumerate() {
        assert_eq!(
            *got, colour,
            "char {i} of {needle:?} is coloured unlike the rest of it, in {line_text:?}"
        );
    }
    colour
}

const SVG: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<!-- a logo -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <title>Fish &amp; chips</title>
  <path d="M4 4h16v16H4z" fill="#ff8800"/>
</svg>
"##;

#[test]
fn svg_and_other_xml_files_are_xml() {
    for path in ["logo.svg", "feed.xml", "schema.xsd", "style.xsl", "t.XSLT"] {
        assert_eq!(
            languages::by_path(path).map(|l| l.name),
            Some("xml"),
            "{path}"
        );
    }
}

#[test]
fn an_svg_highlights_its_tags_attributes_values_and_comments() {
    let (mut h, b) = parsed(SVG);
    assert_eq!(
        colour_of(&mut h, &b, 0, "xml", 0),
        KEYWORD,
        "the declaration"
    );
    assert_eq!(colour_of(&mut h, &b, 1, "a logo", 0), COMMENT);
    assert_eq!(colour_of(&mut h, &b, 2, "svg", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 2, "viewBox", 0), PROPERTY);
    assert_eq!(colour_of(&mut h, &b, 2, "0 0 24 24", 0), STRING);
    assert_eq!(colour_of(&mut h, &b, 3, "title", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 3, "&amp;", 0), CONSTANT, "an entity");
    assert_eq!(colour_of(&mut h, &b, 3, "title", 1), TAG, "the closing tag");
    assert_eq!(
        colour_of(&mut h, &b, 4, "path", 0),
        TAG,
        "a self-closing tag"
    );
    assert_eq!(colour_of(&mut h, &b, 4, "#ff8800", 0), STRING);
    assert_eq!(colour_of(&mut h, &b, 5, "svg", 0), TAG);
}

#[test]
fn a_tag_just_begun_still_highlights_the_document_around_it() {
    // The moment after typing `<` for a new child: the grammar recovers and the
    // enclosing element still closes. (An element left open is a different
    // matter: XML's end tags must match, so `<rect x="1">` before `</svg>`
    // leaves the `</svg>` an error, as an XML parser would.)
    let (mut h, b) = parsed("<svg width=\"10\">\n  <\n</svg>\n");
    assert_eq!(colour_of(&mut h, &b, 0, "svg", 0), TAG);
    assert_eq!(colour_of(&mut h, &b, 0, "width", 0), PROPERTY);
    assert_eq!(colour_of(&mut h, &b, 0, "10", 0), STRING);
    assert_eq!(
        colour_of(&mut h, &b, 2, "svg", 0),
        TAG,
        "the element still closes"
    );
}

#[test]
fn incremental_reparse_matches_a_full_reparse() {
    let edits: Vec<Vec<Edit>> = vec![
        // An attribute added inside a tag.
        vec![Edit::insert(
            SVG.find("<path").unwrap() + 5,
            " stroke=\"none\"",
        )],
        // A comment opened that swallows the rest, then closed again.
        vec![Edit::insert(SVG.find("<title").unwrap(), "<!--")],
        vec![Edit::insert(SVG.find("</title>").unwrap() + 12, "-->")],
        // The declaration removed.
        vec![Edit::delete(0..39)],
        // Several at once, across lines.
        vec![
            Edit::insert(0, "<?xml version=\"1.1\"?>\n"),
            Edit::insert(30, "\n<g>"),
            Edit::insert(60, "</g>"),
        ],
    ];
    let mut buffer = Buffer::from_text(SVG);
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
