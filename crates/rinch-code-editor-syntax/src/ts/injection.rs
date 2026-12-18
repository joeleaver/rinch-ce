//! A second language parsed across parts of a host document: the HTML between
//! a template's tags.
//!
//! # One document, many pieces
//!
//! This is tree-sitter's *combined* injection. Every host node of the
//! configured kinds (Jinja's `content` and `raw_body`) is one piece, and the
//! pieces together, in document order, are parsed as **one** HTML document
//! through [`Parser::set_included_ranges`]. The parser reads only those bytes,
//! but every node it produces is positioned in the real document, so its
//! captures paint where they belong with no offset translation.
//!
//! Parsing the pieces together is what makes template HTML come out right. In
//! `<a href="{{ url }}">` the tag splits the HTML in two; apart, neither half
//! is well formed, while together they are `<a href="">`, an element with an
//! attribute whose value spans the tag.
//!
//! # Captures are clipped to the pieces
//!
//! An injected node can span a gap: that attribute value starts before the tag
//! and ends after it. Painted whole, it would colour `{{ url }}`'s identifier
//! as an HTML string wherever the host's own query leaves it uncaptured. So
//! each injected capture is cut to the pieces it covers, and the host's text
//! between them is the host's alone.
//!
//! # Incremental, like the host
//!
//! An edit is applied to this tree as to the host's, and the reparse reuses it.
//! The pieces are recomputed from the host's new tree each time; where they
//! moved, tree-sitter reparses what changed, given the new ranges and the old
//! tree. Recomputing walks the host tree's matching nodes — linear in the
//! number of tags and text runs, which for a template is small next to the
//! parse itself.

use std::ops::Range;

use rinch_code_editor_buffer::Buffer;
use streaming_iterator::StreamingIterator;
use tree_sitter::{InputEdit, Language, Parser, Query, QueryCursor, Tree};

use super::SyntaxError;
use super::languages::CombinedInjection;
use super::paint::Capture;
use super::rope_input;
use crate::theme::Theme;
use crate::token::TokenMetadata;

/// The injected language's parse of one buffer, kept in step with the host's.
pub(super) struct InjectedLayer {
    parser: Parser,
    /// The injected language's highlight query.
    query: Query,
    /// Matches the host nodes that are the pieces, captured as `@piece`.
    pieces_query: Query,
    /// `None` while there are no pieces (a template that is all tags) or the
    /// host has no tree.
    tree: Option<Tree>,
    /// The pieces, ascending and disjoint, as the parser was last given them.
    ranges: Vec<tree_sitter::Range>,
    /// `capture_metadata[i]` is the resolved style of `query`'s capture `i`.
    capture_metadata: Vec<TokenMetadata>,
    /// Runs `query` over `tree`.
    cursor: QueryCursor,
    /// Runs `pieces_query` over the host's tree.
    pieces_cursor: QueryCursor,
}

impl InjectedLayer {
    /// A layer for `injection`, parsed by `language` and styled by
    /// `highlights`, over documents of the `host` language.
    pub(super) fn new(
        host: &Language,
        injection: &CombinedInjection,
        language: &Language,
        highlights: &str,
        theme: &Theme,
    ) -> Result<Self, SyntaxError> {
        let mut parser = Parser::new();
        parser
            .set_language(language)
            .map_err(SyntaxError::Language)?;
        let query = Query::new(language, highlights).map_err(SyntaxError::Query)?;
        let pieces = injection
            .nodes
            .iter()
            .map(|kind| format!("({kind})"))
            .collect::<Vec<_>>()
            .join(" ");
        let pieces_query =
            Query::new(host, &format!("[{pieces}] @piece")).map_err(SyntaxError::Query)?;
        let capture_metadata = resolve(&query, theme);
        Ok(Self {
            parser,
            query,
            pieces_query,
            tree: None,
            ranges: Vec::new(),
            capture_metadata,
            cursor: QueryCursor::new(),
            pieces_cursor: QueryCursor::new(),
        })
    }

    /// Apply one edit to the tree, exactly as the host's was.
    pub(super) fn edit(&mut self, edit: &InputEdit) {
        if let Some(tree) = self.tree.as_mut() {
            tree.edit(edit);
        }
    }

    /// Drop the tree and the pieces, so the next [`reparse`](Self::reparse)
    /// parses from scratch.
    pub(super) fn clear(&mut self) {
        self.tree = None;
        self.ranges.clear();
    }

    /// Bring the tree up to date with `host`, the host's tree of `buffer`:
    /// recompute the pieces and reparse, reusing the edited tree if there is
    /// one. `None` drops the tree (the host has none).
    pub(super) fn reparse(&mut self, buffer: &Buffer, host: Option<&Tree>) {
        let Some(host) = host else {
            self.clear();
            return;
        };
        self.collect_ranges(buffer, host);
        if self.ranges.is_empty() {
            // An empty range list means "the whole document" to tree-sitter.
            // Clipping would discard every capture of that parse anyway (there
            // is no piece to keep them in), so this is not about colours: it
            // skips parsing a whole template as HTML for nothing.
            self.tree = None;
            return;
        }
        self.parser
            .set_included_ranges(&self.ranges)
            .expect("pieces are sorted, disjoint and non-empty by construction");
        let old = self.tree.take();
        self.tree = rope_input::parse(&mut self.parser, buffer, old.as_ref());
        if self.tree.is_none() {
            // As for the host: never leave a stale tree in place.
            self.tree = rope_input::parse(&mut self.parser, buffer, None);
        }
    }

    /// Append every capture intersecting `bytes` to `out`, each cut to the
    /// pieces it covers.
    pub(super) fn collect_captures(
        &mut self,
        buffer: &Buffer,
        bytes: Range<usize>,
        out: &mut Vec<Capture>,
    ) {
        let Some(tree) = self.tree.as_ref() else {
            return;
        };
        self.cursor.set_byte_range(bytes);
        let provider = rope_input::RopeProvider(buffer.rope());
        let mut matches = self.cursor.matches(&self.query, tree.root_node(), provider);
        while let Some(m) = matches.next() {
            for capture in m.captures() {
                let node = capture.node;
                let metadata = self.capture_metadata[capture.index as usize];
                clip(
                    &self.ranges,
                    node.start_byte()..node.end_byte(),
                    |start_byte, end_byte| {
                        out.push(Capture {
                            start_byte,
                            end_byte,
                            pattern_index: m.pattern_index,
                            metadata,
                            injected: true,
                        });
                    },
                );
            }
        }
    }

    /// Re-resolve every capture's style against `theme`.
    pub(super) fn set_theme(&mut self, theme: &Theme) {
        self.capture_metadata = resolve(&self.query, theme);
    }

    /// Recompute the pieces from `host`. Query matches come in document
    /// order, and pieces never nest, so they arrive sorted; sorting and
    /// merging anyway keeps the parser's precondition (ascending, disjoint)
    /// true whatever a grammar does. Empty pieces are dropped: they contain
    /// nothing to parse.
    fn collect_ranges(&mut self, buffer: &Buffer, host: &Tree) {
        self.ranges.clear();
        let provider = rope_input::RopeProvider(buffer.rope());
        let mut matches =
            self.pieces_cursor
                .matches(&self.pieces_query, host.root_node(), provider);
        while let Some(m) = matches.next() {
            for capture in m.captures() {
                let range = capture.node.range();
                if range.start_byte < range.end_byte {
                    self.ranges.push(range);
                }
            }
        }
        self.ranges.sort_by_key(|r| r.start_byte);
        self.ranges.dedup_by(|next, prev| {
            if next.start_byte <= prev.end_byte {
                if next.end_byte > prev.end_byte {
                    prev.end_byte = next.end_byte;
                    prev.end_point = next.end_point;
                }
                true
            } else {
                false
            }
        });
    }
}

fn resolve(query: &Query, theme: &Theme) -> Vec<TokenMetadata> {
    query
        .capture_names()
        .iter()
        .map(|name| theme.resolve(name))
        .collect()
}

/// Call `emit` with each part of `span` that lies inside `ranges` (ascending
/// and disjoint), in order.
fn clip(ranges: &[tree_sitter::Range], span: Range<usize>, mut emit: impl FnMut(usize, usize)) {
    let first = ranges.partition_point(|r| r.end_byte <= span.start);
    for r in &ranges[first..] {
        if r.start_byte >= span.end {
            break;
        }
        let start = span.start.max(r.start_byte);
        let end = span.end.min(r.end_byte);
        if start < end {
            emit(start, end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clip;
    use tree_sitter::{Point, Range};

    fn r(start: usize, end: usize) -> Range {
        Range {
            start_byte: start,
            end_byte: end,
            start_point: Point::new(0, start),
            end_point: Point::new(0, end),
        }
    }

    fn clipped(ranges: &[Range], span: std::ops::Range<usize>) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        clip(ranges, span, |a, b| out.push((a, b)));
        out
    }

    #[test]
    fn a_span_inside_one_piece_is_kept_whole() {
        assert_eq!(clipped(&[r(0, 10), r(20, 30)], 2..8), vec![(2, 8)]);
    }

    #[test]
    fn a_span_across_a_gap_is_cut_at_it() {
        assert_eq!(
            clipped(&[r(0, 10), r(20, 30), r(40, 50)], 5..45),
            vec![(5, 10), (20, 30), (40, 45)]
        );
    }

    #[test]
    fn a_span_in_a_gap_paints_nothing() {
        assert_eq!(clipped(&[r(0, 10), r(20, 30)], 12..18), vec![]);
        assert_eq!(clipped(&[r(0, 10), r(20, 30)], 10..20), vec![]);
    }

    #[test]
    fn a_span_past_every_piece_paints_nothing() {
        assert_eq!(clipped(&[r(0, 10)], 30..40), vec![]);
        assert_eq!(clipped(&[], 0..40), vec![]);
    }
}
