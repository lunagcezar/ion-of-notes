//! Workspace diffing for the persistence write path.
//!
//! The UI compares the last committed snapshot with the current one to decide
//! whether a single-page `PATCH` is enough or a full-workspace `PUT` is
//! required (spec-020).

use std::collections::HashMap;

use super::{Page, Workspace};

/// Pages affected by moving from one workspace snapshot to another.
///
/// Detection uses copy-on-write handle identity plus position/order checks, so
/// unchanged pages are skipped without deep equality or serialization. The
/// PostgreSQL adapter rewrites only changed pages (their block rows are then
/// diffed within that page) and deletes removed pages/blocks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceChanges {
    /// Added, modified, moved or position-changed page ids in `after` order.
    pub changed_pages: Vec<String>,
    /// Page ids present before but absent from `after`.
    pub removed_pages: Vec<String>,
}

impl WorkspaceChanges {
    pub fn is_empty(&self) -> bool {
        self.changed_pages.is_empty() && self.removed_pages.is_empty()
    }
}

/// The difference between two workspace snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageDiff {
    /// Pages whose content changed, in the `after` page order.
    pub changed: Vec<String>,
    /// Pages present only in `after`, in the `after` page order.
    pub added: Vec<String>,
    /// Pages present only in `before`, in the `before` page order.
    pub removed: Vec<String>,
    /// True when the same set of pages appears in a different order.
    pub reordered: bool,
    /// True when the workspace name or workspace settings changed.
    pub settings_changed: bool,
    /// True when the v2 comment collection changed. Comments live outside the
    /// page tree, so page equality alone cannot see resolve/read/mute/reaction
    /// edits (spec-182).
    pub comments_changed: bool,
    /// An image changed owners and both pages must be saved atomically.
    pub moved_image: bool,
    /// Typed databases, data sources or views changed and need a full replace.
    pub databases_changed: bool,
}

impl PageDiff {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
            && self.added.is_empty()
            && self.removed.is_empty()
            && !self.reordered
            && !self.settings_changed
            && !self.comments_changed
            && !self.moved_image
            && !self.databases_changed
    }

    /// A structural or workspace-level change needs the full snapshot.
    pub fn requires_full_replace(&self) -> bool {
        !self.added.is_empty()
            || !self.removed.is_empty()
            || self.reordered
            || self.settings_changed
            || self.comments_changed
            || self.moved_image
            || self.databases_changed
    }
}

impl Workspace {
    /// Compute page-level structural changes between this snapshot and
    /// `after` using copy-on-write pointer identity for unchanged pages.
    pub fn changes_since(&self, after: &Workspace) -> WorkspaceChanges {
        let before_by_id: HashMap<&str, (usize, &Page)> = self
            .pages
            .iter()
            .enumerate()
            .map(|(index, page)| (page.id.as_str(), (index, page)))
            .collect();
        let after_ids: std::collections::HashSet<&str> =
            after.pages.iter().map(|page| page.id.as_str()).collect();
        let mut changed_pages = Vec::new();
        for (index, page) in after.pages.iter().enumerate() {
            let unchanged = before_by_id
                .get(page.id.as_str())
                .is_some_and(|(old_index, old_page)| *old_index == index && old_page.ptr_eq(page));
            if !unchanged {
                changed_pages.push(page.id.clone());
            }
        }
        let removed_pages = self
            .pages
            .iter()
            .filter(|page| !after_ids.contains(page.id.as_str()))
            .map(|page| page.id.clone())
            .collect();
        WorkspaceChanges {
            changed_pages,
            removed_pages,
        }
    }

    /// Compare `self` (the last committed state) with `after` (the current UI
    /// state) without cloning either workspace.
    pub fn diff(&self, after: &Workspace) -> PageDiff {
        let before_by_id: HashMap<&str, &Page> =
            self.pages.iter().map(|p| (p.id.as_str(), p)).collect();
        let after_by_id: HashMap<&str, &Page> =
            after.pages.iter().map(|p| (p.id.as_str(), p)).collect();

        let mut diff = PageDiff::default();
        for page in &after.pages {
            match before_by_id.get(page.id.as_str()) {
                None => diff.added.push(page.id.clone()),
                Some(old) if *old != page => diff.changed.push(page.id.clone()),
                _ => {}
            }
        }
        for page in &self.pages {
            if !after_by_id.contains_key(page.id.as_str()) {
                diff.removed.push(page.id.clone());
            }
        }

        let same_ids = before_by_id.len() == after_by_id.len()
            && after_by_id.keys().all(|id| before_by_id.contains_key(id));
        diff.reordered = same_ids
            && !self
                .pages
                .iter()
                .map(|p| p.id.as_str())
                .eq(after.pages.iter().map(|p| p.id.as_str()));
        diff.settings_changed = self.name != after.name || self.settings != after.settings;
        diff.comments_changed = self.comments != after.comments;
        diff.databases_changed = self.databases != after.databases
            || self.data_sources != after.data_sources
            || self.views != after.views;
        if diff.changed.len() > 1 {
            diff.moved_image = diff.changed.iter().any(|source| {
                before_by_id[source.as_str()]
                    .blocks
                    .iter()
                    .filter(|block| block.kind == super::BlockKind::Image)
                    .any(|block| {
                        after
                            .page_id_for_block(&block.id)
                            .is_some_and(|owner| &owner != source)
                    })
            });
        }
        diff
    }
}
