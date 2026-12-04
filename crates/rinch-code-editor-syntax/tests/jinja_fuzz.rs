#![cfg(feature = "lang-jinja")]
//! Random edits to a template, checking after each that the incremental
//! highlighter (host and injected HTML trees edited and reparsed together)
//! paints exactly what a fresh parse of the same text paints.

use rinch_code_editor_buffer::{Buffer, Change, Edit};
use rinch_code_editor_syntax::{
    Highlighter, LineTokens, Rgba, Style, Theme, TreeSitterHighlighter, languages,
};

/// Fragments that open, close and split tags of both languages.
const FRAGMENTS: &[&str] = &[
    "{{ x }}",
    "{% if a %}",
    "{% endif %}",
    "{% raw %}",
    "{% endraw %}",
    "<a href=\"",
    "\">",
    "</a>",
    "<p>",
    "</p>",
    "{#",
    "#}",
    "<!--",
    "-->",
    "\n",
    " ",
    "x",
    "\"",
    "<",
    ">",
    "{",
    "}",
    "%",
    "é",
    "{{",
    "}}",
];

const START: &str = "<ul>{% for p in ps %}<li class=\"{{ c }}\">{{ p }}</li>{% endfor %}</ul>\n\
                     {% raw %}<b>x</b>{% endraw %}";

fn theme() -> Theme {
    let names = [
        "keyword",
        "tag",
        "attribute",
        "string",
        "comment",
        "property",
        "variable",
        "punctuation",
    ];
    names
        .iter()
        .zip(2u8..)
        .fold(
            Theme::builder().default_foreground(Rgba::rgb(1, 1, 1)),
            |builder, (name, n)| builder.rule(*name, Style::fg(Rgba::rgb(n, n, n))),
        )
        .build()
}

fn highlighter(buffer: &Buffer) -> TreeSitterHighlighter {
    let config = languages::by_name("jinja").expect("lang-jinja is enabled");
    let mut h = TreeSitterHighlighter::for_language(config, theme()).expect("jinja loads");
    h.reset(buffer);
    h
}

fn tokens(h: &mut TreeSitterHighlighter, buffer: &Buffer) -> Vec<LineTokens> {
    let mut out = Vec::new();
    h.tokens(buffer, 0..buffer.len_lines(), &mut out);
    out
}

/// xorshift64: deterministic, so a failure names a reproducible round and step.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// One to three non-overlapping inserts and deletes, in ascending order.
fn random_edits(rng: &mut Rng, len: usize) -> Vec<Edit> {
    let mut edits = Vec::new();
    let mut pos = 0;
    for _ in 0..1 + rng.below(3) {
        if pos > len {
            break;
        }
        let at = pos + rng.below(len - pos + 1);
        if rng.below(2) == 0 || at == len {
            edits.push(Edit::insert(at, FRAGMENTS[rng.below(FRAGMENTS.len())]));
            pos = at + 1;
        } else {
            let end = (at + 1 + rng.below(8)).min(len);
            edits.push(Edit::delete(at..end));
            pos = end + 1;
        }
    }
    edits
}

#[test]
fn incremental_highlighting_matches_a_fresh_parse_after_random_edits() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for round in 0..100 {
        let mut buffer = Buffer::from_text(START);
        let mut incremental = highlighter(&buffer);
        for step in 0..40 {
            let edits = random_edits(&mut rng, buffer.len_chars());
            let change = Change::apply(&mut buffer, edits);
            incremental.apply_change(&buffer, &change);
            let fresh = tokens(&mut highlighter(&buffer), &buffer);
            assert_eq!(
                tokens(&mut incremental, &buffer),
                fresh,
                "round {round}, step {step}: {:?}",
                buffer.text()
            );
        }
    }
}
