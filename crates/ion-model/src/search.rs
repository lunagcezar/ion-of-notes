//! Ranked search over page titles, block text and inline table rows.
//!
//! Search documents are cached per page. Mutating a page marks only that page
//! dirty, so a query after an edit re-indexes the edited page instead of every
//! page in the workspace (spec-109).

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

use super::{Page, SearchResult, Workspace};

/// One page's normalized search representation.
#[derive(Debug, Clone)]
pub(crate) struct SearchDocument {
    pub(crate) page_id: String,
    pub(crate) title: String,
    pub(crate) title_lower: String,
    pub(crate) body_text: String,
    pub(crate) body_lower: String,
}

impl SearchDocument {
    fn from_page(page: &Page) -> Self {
        let rows = page
            .rows
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let body_text = if rows.is_empty() {
            page.plain_text()
        } else {
            format!("{} {}", page.plain_text(), rows)
        };
        Self {
            page_id: page.id.clone(),
            title: page.title.clone(),
            title_lower: page.title.to_lowercase(),
            body_lower: body_text.to_lowercase(),
            body_text,
        }
    }
}

#[derive(Debug, Default)]
struct SearchCache {
    documents: HashMap<String, SearchDocument>,
    dirty: HashSet<String>,
    initialized: bool,
}

/// Runtime-only search cache. Cloning a workspace drops the cache so an undo
/// snapshot does not duplicate every indexed body (spec-109).
#[derive(Debug, Default)]
pub(crate) struct SearchCacheCell(Mutex<SearchCache>);

impl Clone for SearchCacheCell {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl SearchCacheCell {
    /// Mark one page for re-indexing.
    pub(crate) fn mark_dirty(&self, page_id: &str) {
        let mut cache = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.dirty.insert(page_id.to_string());
    }

    /// Drop a removed page from the cache.
    pub(crate) fn remove(&self, page_id: &str) {
        let mut cache = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.documents.remove(page_id);
        cache.dirty.remove(page_id);
    }

    fn documents<'a>(&'a self, pages: &[Page]) -> MutexGuard<'a, SearchCache> {
        let mut cache = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !cache.initialized {
            cache.documents.clear();
            cache.dirty = pages.iter().map(|page| page.id.clone()).collect();
            cache.initialized = true;
        }
        if !cache.dirty.is_empty() {
            let dirty = std::mem::take(&mut cache.dirty);
            let by_id: HashMap<&str, &Page> =
                pages.iter().map(|page| (page.id.as_str(), page)).collect();
            for page_id in dirty {
                match by_id.get(page_id.as_str()) {
                    Some(page) => {
                        cache
                            .documents
                            .insert(page_id, SearchDocument::from_page(page));
                    }
                    None => {
                        cache.documents.remove(&page_id);
                    }
                }
            }
        }
        cache
    }
}

impl Workspace {
    /// Case-insensitive search over titles, block text, and row names.
    /// Ranking: title prefix (3) > title contains (2) > body contains (1).
    pub fn search(&self, query: &str) -> Vec<SearchResult> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let cache = self.search_cache.documents(&self.pages);
        let mut ranked: Vec<(u32, usize, SearchResult)> = Vec::new();
        for (index, page) in self.pages.iter().enumerate() {
            if page.archived || page.trashed {
                continue;
            }
            let Some(document) = cache.documents.get(&page.id) else {
                continue;
            };
            let score = if document.title_lower.starts_with(&q) {
                3
            } else if document.title_lower.contains(&q) {
                2
            } else if document.body_lower.contains(&q) {
                1
            } else {
                0
            };
            if score == 0 {
                continue;
            }
            let snippet = if score >= 2 {
                document.title.clone()
            } else {
                excerpt(&document.body_text, &document.body_lower, &q)
            };
            ranked.push((
                score,
                index,
                SearchResult {
                    page_id: document.page_id.clone(),
                    page_title: document.title.clone(),
                    snippet,
                    score,
                },
            ));
        }
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        ranked.into_iter().map(|(_, _, r)| r).collect()
    }
}

/// A short case-insensitive excerpt around the first match.
///
/// `lower` is the already-lowercased body. `find` returns a byte offset, which
/// is converted to a character offset before slicing so accented and multibyte
/// text keeps the excerpt aligned.
fn excerpt(text: &str, lower: &str, query: &str) -> String {
    let start_byte = lower.find(query).unwrap_or(0);
    let start_chars = lower[..start_byte].chars().count();
    let clipped: String = text.chars().skip(start_chars).take(90).collect();
    if clipped.chars().count() == 90 {
        format!("{clipped}...")
    } else {
        clipped
    }
}
