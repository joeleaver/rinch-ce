//! The state behind a find widget: one query over one document, the matches
//! it has, and the find/replace operations a widget's buttons call.
//!
//! [`FindState`] holds no reference to the document. Each operation takes the
//! [`EditorModel`] it acts on, and the state keeps what it computed — the
//! document's text and its matches — keyed on the model's
//! [`version`](EditorModel::version), so an unchanged document is never read
//! or searched twice. A view that shows a *different* model in the same
//! widget (switching tabs) calls [`FindState::invalidate`], since two models
//! can be at the same version.
//!
//! Navigation is always relative to the primary selection, as in Monaco: *next*
//! selects the first match after the selection, *previous* the last one before
//! it, both wrapping around the document. A selection that *is* a match is the
//! "current" one — the `3` of "3 of 12".

use std::ops::Range;

use crate::model::{EditSummary, EditorModel};
use crate::search::{SearchError, SearchQuery, Searcher};
use rinch_code_editor_buffer::{Selection, Selections};

/// How many matches a widget lists and highlights at most — Monaco's limit.
/// Past it the count reads "19999+", and navigation and *replace all* still
/// reach every match: only the list is capped.
pub const MAX_MATCHES: usize = 19_999;

/// What the widget's count says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindStatus {
    /// Nothing typed yet.
    Empty,
    /// The pattern is not a valid regular expression.
    Invalid(String),
    /// A valid query with no match in the document.
    NoResults,
    /// `total` matches (at least that many when `capped`); `current` is the
    /// 1-based index of the match the selection is, if it is one. The list
    /// is of non-overlapping matches, so stepping onto a match that overlaps
    /// them (`aa` in `aaa`, from offset 1) has no index: `None`, "? of N".
    Results {
        current: Option<usize>,
        total: usize,
        capped: bool,
    },
}

#[derive(Debug, Default)]
struct Cache {
    version: u64,
    text: String,
    /// The capped match list, or `None` until something asks for it.
    matches: Option<(Vec<Range<usize>>, bool)>,
}

/// One find widget's query and what it has found. See the module docs.
#[derive(Debug)]
pub struct FindState {
    query: SearchQuery,
    searcher: Result<Option<Searcher>, SearchError>,
    cache: Option<Cache>,
}

impl Default for FindState {
    fn default() -> Self {
        Self::new()
    }
}

impl FindState {
    pub fn new() -> Self {
        Self {
            query: SearchQuery::default(),
            searcher: Ok(None),
            cache: None,
        }
    }

    pub fn query(&self) -> &SearchQuery {
        &self.query
    }

    /// Change the query. Returns whether it changed.
    pub fn set_query(&mut self, query: SearchQuery) -> bool {
        if query == self.query {
            return false;
        }
        self.searcher = query.compile();
        self.query = query;
        if let Some(cache) = &mut self.cache {
            cache.matches = None;
        }
        true
    }

    /// Forget everything computed from the document. Needed only when the
    /// state is pointed at a different model; edits are noticed on their own.
    pub fn invalidate(&mut self) {
        self.cache = None;
    }

    /// Why the query cannot be searched for, if it cannot.
    pub fn error(&self) -> Option<&SearchError> {
        self.searcher.as_ref().err()
    }

    /// The matches to highlight, in document order, at most [`MAX_MATCHES`].
    pub fn matches(&mut self, model: &EditorModel) -> &[Range<usize>] {
        &self.match_list(model).0
    }

    /// The count line: see [`FindStatus`].
    pub fn status(&mut self, model: &EditorModel) -> FindStatus {
        match &self.searcher {
            Err(SearchError::InvalidRegex(why)) => return FindStatus::Invalid(why.clone()),
            Ok(None) => return FindStatus::Empty,
            Ok(Some(_)) => {}
        }
        let sel = model.selections().primary().range();
        let (matches, capped) = self.match_list(model);
        if matches.is_empty() {
            return FindStatus::NoResults;
        }
        let current = matches
            .binary_search_by(|m| (m.start, m.end).cmp(&(sel.start, sel.end)))
            .ok()
            .map(|i| i + 1);
        FindStatus::Results {
            current,
            total: matches.len(),
            capped: *capped,
        }
    }

    /// Select the next match after the primary selection, wrapping to the
    /// top. Returns the match, or `None` (selection untouched) if there is
    /// none.
    pub fn select_next(&mut self, model: &mut EditorModel) -> Option<Range<usize>> {
        let sel = model.selections().primary().range();
        let found = {
            let (searcher, text) = self.prepare(model)?;
            let buffer = model.buffer();
            let mut found = searcher.find_from(text, buffer, sel.end);
            // An empty match at the caret is the selection already: step past,
            // or at the very end of the document, on to the wrap.
            if found.as_ref() == Some(&sel) && sel.is_empty() {
                found = (sel.end < buffer.len_chars())
                    .then(|| searcher.find_from(text, buffer, sel.end + 1))
                    .flatten();
            }
            found.or_else(|| searcher.find_from(text, buffer, 0))
        };
        select(model, found)
    }

    /// Select the last match before the primary selection, wrapping to the
    /// bottom. Returns the match, or `None` if there is none.
    pub fn select_prev(&mut self, model: &mut EditorModel) -> Option<Range<usize>> {
        let sel = model.selections().primary().range();
        let found = {
            let (searcher, text) = self.prepare(model)?;
            let buffer = model.buffer();
            // An empty match at the caret is the selection already: pass over
            // it, to the match before (which may end right at the caret).
            let except = sel.is_empty().then(|| sel.clone());
            searcher
                .find_last_before_except(text, buffer, sel.start, except.clone())
                .or_else(|| {
                    searcher.find_last_before_except(text, buffer, buffer.len_chars(), except)
                })
                // The caret's own empty match is the only one: it is found, as
                // `select_next` finds it.
                .or_else(|| searcher.find_last_before(text, buffer, buffer.len_chars()))
        };
        select(model, found)
    }

    /// Select the first match at or after char `offset`, wrapping — what a
    /// widget does as the query is typed, from where the search began, so the
    /// selection does not run ahead of the typing.
    pub fn select_from(&mut self, model: &mut EditorModel, offset: usize) -> Option<Range<usize>> {
        let found = {
            let (searcher, text) = self.prepare(model)?;
            let buffer = model.buffer();
            searcher
                .find_from(text, buffer, offset)
                .or_else(|| searcher.find_from(text, buffer, 0))
        };
        select(model, found)
    }

    /// *Replace*: if the primary selection is a match, replace it with
    /// `template` (expanded in regex mode), then select the next match.
    /// Otherwise only select the next match, as Monaco does, so the first
    /// press shows what the second will replace. Returns the edit, if one
    /// was made.
    pub fn replace(&mut self, model: &mut EditorModel, template: &str) -> Option<EditSummary> {
        let sel = model.selections().primary().range();
        let replacement = {
            let (searcher, text) = self.prepare(model)?;
            searcher.replacement_at(text, model.buffer(), sel.clone(), template)
        };
        let summary = match replacement {
            Some(text) => {
                let summary = model.replace_ranges(vec![(sel, text)])?;
                // Search on from the end of what was inserted, never inside it.
                let primary = *model.selections().primary();
                model.set_selections(Selections::single(Selection::cursor(primary.end())));
                Some(summary)
            }
            None => None,
        };
        self.select_next(model);
        summary
    }

    /// *Replace all*: every match, as one undo step. Returns the edit and how
    /// many matches it replaced, or `None` if there were none or the model is
    /// read-only.
    pub fn replace_all(
        &mut self,
        model: &mut EditorModel,
        template: &str,
    ) -> Option<(EditSummary, usize)> {
        let replacements = {
            let (searcher, text) = self.prepare(model)?;
            searcher.replacements(text, template)
        };
        let count = replacements.len();
        model.replace_ranges(replacements).map(|s| (s, count))
    }

    /// The searcher and the document's text, refreshing the text if the
    /// document changed. `None` for an empty or invalid query.
    fn prepare(&mut self, model: &EditorModel) -> Option<(&Searcher, &str)> {
        let searcher = self.searcher.as_ref().ok()?.as_ref()?;
        let cache = refresh(&mut self.cache, model);
        Some((searcher, &cache.text))
    }

    fn match_list(&mut self, model: &EditorModel) -> &(Vec<Range<usize>>, bool) {
        const NONE: &(Vec<Range<usize>>, bool) = &(Vec::new(), false);
        let Ok(Some(searcher)) = &self.searcher else {
            return NONE;
        };
        let cache = refresh(&mut self.cache, model);
        let text = &cache.text;
        cache
            .matches
            .get_or_insert_with(|| searcher.find_all(text, MAX_MATCHES))
    }
}

/// The cache, rebuilt if it is missing or from another version.
fn refresh<'c>(cache: &'c mut Option<Cache>, model: &EditorModel) -> &'c mut Cache {
    if cache.as_ref().is_none_or(|c| c.version != model.version()) {
        *cache = Some(Cache {
            version: model.version(),
            text: model.text(),
            matches: None,
        });
    }
    cache.as_mut().expect("just filled")
}

fn select(model: &mut EditorModel, found: Option<Range<usize>>) -> Option<Range<usize>> {
    let m = found?;
    model.set_selections(Selections::single(Selection::new(m.start, m.end)));
    Some(m)
}
