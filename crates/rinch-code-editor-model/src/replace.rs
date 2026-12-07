//! Replacing found text: the model half of *replace* and *replace all*.

use std::ops::Range;

use rinch_code_editor_buffer::{Edit, Selection, Selections};

use crate::model::{EditKind, EditSummary, EditorModel};

impl EditorModel {
    /// Replace each char range with its text, all as **one** change and so one
    /// undo step — what *replace all* needs, however many matches it finds.
    ///
    /// The ranges are in the document's current coordinates, may come in any
    /// order, and must not overlap (matches of one search never do). Every
    /// selection rides the change: its start stays before text inserted at it
    /// and its end goes after, so a selection that was exactly a replaced
    /// range ends up selecting the replacement. A caret stays a caret, after
    /// any text inserted at it.
    ///
    /// Refused — `None`, nothing changed — while the model is read-only, and
    /// when there is nothing to replace. Closes the open undo group on both
    /// sides, so a replace never undoes together with typing.
    pub fn replace_ranges(
        &mut self,
        replacements: Vec<(Range<usize>, String)>,
    ) -> Option<EditSummary> {
        if self.is_read_only() || replacements.is_empty() {
            return None;
        }
        let len = self.len_chars();
        let mut edits: Vec<Edit> = replacements
            .into_iter()
            .map(|(r, text)| {
                let end = r.end.min(len);
                Edit::replace(r.start.min(end)..end, text)
            })
            .collect();
        edits.sort_by_key(|e| (e.range.start, e.range.end));

        let before = self.selections();
        let items = before
            .iter()
            .map(|sel| {
                if sel.is_empty() {
                    return Selection::cursor(map_offset(&edits, sel.start(), true));
                }
                let start = map_offset(&edits, sel.start(), false);
                let end = map_offset(&edits, sel.end(), true);
                if sel.is_reversed() {
                    Selection::new(end, start)
                } else {
                    Selection::new(start, end)
                }
            })
            .collect();
        let after = Selections::new(items, before.primary_index());
        Some(self.commit(EditKind::Insert, false, edits, after))
    }
}

/// Where pre-change char `offset` lands after `edits` (sorted, disjoint).
/// An offset strictly inside a replaced range — or at an insertion point —
/// goes to the start of the replacement, or with `after` to its end. An
/// offset at a replaced range's edges stays outside it: before it at its
/// start, after it at its end.
///
/// Not the buffer's `Change::map_offset`: that sends an offset inside a
/// replaced range to the replacement's end, where a selection's start must go
/// to its start.
fn map_offset(edits: &[Edit], offset: usize, after: bool) -> usize {
    let mut delta: isize = 0;
    for e in edits {
        let (start, end) = (e.range.start, e.range.end);
        let inserted = e.text.chars().count() as isize;
        let removed = (end - start) as isize;
        let pure_insert = removed == 0;
        if offset < start || (offset == start && !pure_insert) {
            break;
        }
        if offset < end || (pure_insert && offset == start) {
            let at = start as isize + delta;
            return if after {
                (at + inserted) as usize
            } else {
                at as usize
            };
        }
        // At or past the end of a replacement: after it.
        delta += inserted - removed;
    }
    (offset as isize + delta) as usize
}
