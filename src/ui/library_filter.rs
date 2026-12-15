//! Pure Library view filtering (spec-024).
//!
//! The Library tabs are presentation views over the same page list. Keeping
//! the filtering pure makes the behavior testable without egui.

use crate::model::Page;
use std::collections::HashSet;

/// Pages shown for a Library tab.
///
/// `shared` contains page ids that have a page-specific share (the general
/// `"*"` rule is deliberately ignored here). Unknown tabs are placeholder
/// views with no pages yet.
pub fn pages_for_view<'a>(pages: &'a [Page], tab: &str, shared: &HashSet<String>) -> Vec<&'a Page> {
    match tab {
        "Favorites" => pages
            .iter()
            .filter(|page| page.favorite && !page.archived && !page.trashed)
            .collect(),
        "Shared" => pages
            .iter()
            .filter(|page| shared.contains(&page.id) && !page.archived && !page.trashed)
            .collect(),
        "Private" => pages
            .iter()
            .filter(|page| !shared.contains(&page.id) && !page.archived && !page.trashed)
            .collect(),
        "Recents" | "" => pages
            .iter()
            .filter(|page| !page.archived && !page.trashed)
            .collect(),
        "Archive" => pages
            .iter()
            .filter(|page| page.archived && !page.trashed)
            .collect(),
        "Trash" => pages.iter().filter(|page| page.trashed).collect(),
        _ => Vec::new(),
    }
}

pub struct LibraryRow<'a> {
    pub page: &'a Page,
    pub depth: usize,
    pub has_children: bool,
}

/// Preserve a tab's order within each level and keep children whose parents
/// are outside the filter visible as roots.
pub fn library_outline<'a>(pages: &[&'a Page], expanded: &HashSet<String>) -> Vec<LibraryRow<'a>> {
    use std::collections::HashMap;
    let visible: HashSet<_> = pages.iter().map(|page| page.id.as_str()).collect();
    let mut children: HashMap<_, Vec<&Page>> = HashMap::new();
    for &page in pages {
        let parent = page.parent.as_deref().filter(|id| visible.contains(id));
        children.entry(parent).or_default().push(page);
    }
    let mut pending: Vec<_> = children
        .get(&None)
        .into_iter()
        .flatten()
        .rev()
        .map(|&page| (page, 0))
        .collect();
    let mut rows = Vec::new();
    while let Some((page, depth)) = pending.pop() {
        let nested = children.get(&Some(page.id.as_str()));
        rows.push(LibraryRow {
            page,
            depth,
            has_children: nested.is_some(),
        });
        if expanded.contains(&page.id)
            && let Some(nested) = nested
        {
            pending.extend(nested.iter().rev().map(|&child| (child, depth + 1)));
        }
    }
    rows
}
