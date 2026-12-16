//! Flattened sidebar rows for viewport-limited rendering (spec-147).
//!
//! The sidebar used to recurse over every expanded page on every frame. The
//! renderer now walks this flat list and only paints rows inside the clip rect.

use crate::model::Workspace;
use std::collections::HashSet;
use std::sync::Arc;

/// One visible page row with its tree depth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub page_id: String,
    pub depth: usize,
    pub has_children: bool,
    pub open: bool,
}

/// Cache for the flattened sidebar tree. Scrolling reuses the same rows until
/// the page tree or the expanded set changes (spec-182).
#[derive(Default)]
pub struct SidebarCache {
    key: Option<u64>,
    rows: Arc<Vec<TreeRow>>,
}

impl SidebarCache {
    pub fn get(&mut self, workspace: &Workspace, expanded: &HashSet<String>) -> Arc<Vec<TreeRow>> {
        let key = tree_fingerprint(workspace, expanded);
        if self.key != Some(key) {
            self.rows = Arc::new(visible_tree_rows(workspace, expanded));
            self.key = Some(key);
        }
        Arc::clone(&self.rows)
    }
}

fn tree_fingerprint(workspace: &Workspace, expanded: &HashSet<String>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    workspace.pages.len().hash(&mut hasher);
    for page in &workspace.pages {
        page.id.hash(&mut hasher);
        page.parent.hash(&mut hasher);
        page.archived.hash(&mut hasher);
        page.trashed.hash(&mut hasher);
    }
    let mut expanded: Vec<&str> = expanded.iter().map(String::as_str).collect();
    expanded.sort_unstable();
    for id in expanded {
        id.hash(&mut hasher);
    }
    hasher.finish()
}

/// Flatten the expanded, active page tree in display order.
pub fn visible_tree_rows(workspace: &Workspace, expanded: &HashSet<String>) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    collect(workspace, None, 0, expanded, &mut rows);
    rows
}

fn collect(
    workspace: &Workspace,
    parent: Option<&str>,
    depth: usize,
    expanded: &HashSet<String>,
    rows: &mut Vec<TreeRow>,
) {
    for page in workspace.children(parent) {
        if page.archived || page.trashed {
            continue;
        }
        let has_children = workspace
            .children(Some(&page.id))
            .iter()
            .any(|child| !child.archived && !child.trashed);
        let open = expanded.contains(&page.id);
        rows.push(TreeRow {
            page_id: page.id.clone(),
            depth,
            has_children,
            open,
        });
        if open {
            collect(workspace, Some(&page.id), depth + 1, expanded, rows);
        }
    }
}
