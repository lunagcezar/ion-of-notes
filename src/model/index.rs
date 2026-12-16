//! Derived lookup index for a workspace.
//!
//! The index maps page ids to their position and parents to their child ids.
//! It is rebuilt when pages are added or removed and after deserialization;
//! `Workspace` falls back to a linear scan if a direct `pages` mutation made
//! the index stale (spec-022).

use std::collections::HashMap;
use std::sync::Arc;

use super::{Block, Page};

#[derive(Debug, Clone, Default)]
pub(super) struct WorkspaceIndex {
    positions: HashMap<String, usize>,
    children: HashMap<String, Vec<String>>,
    roots: Vec<String>,
    block_pages: Arc<HashMap<String, String>>,
}

impl WorkspaceIndex {
    pub(super) fn build(pages: &[Page]) -> Self {
        let mut index = Self::default();
        let mut block_pages = HashMap::new();
        for (position, page) in pages.iter().enumerate() {
            index.positions.insert(page.id.clone(), position);
            match &page.parent {
                Some(parent) => index
                    .children
                    .entry(parent.clone())
                    .or_default()
                    .push(page.id.clone()),
                None => index.roots.push(page.id.clone()),
            }
            collect_block_pages(&page.blocks, &page.id, &mut block_pages);
        }
        index.block_pages = Arc::new(block_pages);
        index
    }

    /// Rebuild only the block→page map after a structural block change.
    pub(super) fn rebuild_blocks(&mut self, pages: &[Page]) {
        // Rebuilding replaces the old entries. Do not clone a shared map
        // just to clear it.
        if Arc::get_mut(&mut self.block_pages).is_none() {
            self.block_pages = Arc::default();
        }
        let block_pages = Arc::make_mut(&mut self.block_pages);
        block_pages.clear();
        for page in pages {
            collect_block_pages(&page.blocks, &page.id, block_pages);
        }
    }

    pub(super) fn block_page(&self, id: &str) -> Option<&str> {
        self.block_pages.get(id).map(String::as_str)
    }

    pub(super) fn len(&self) -> usize {
        self.positions.len()
    }

    pub(super) fn position(&self, id: &str) -> Option<usize> {
        self.positions.get(id).copied()
    }

    pub(super) fn children(&self, parent: Option<&str>) -> &[String] {
        match parent {
            Some(id) => self.children.get(id).map(Vec::as_slice).unwrap_or(&[]),
            None => &self.roots,
        }
    }
}

fn collect_block_pages(blocks: &[Block], page_id: &str, map: &mut HashMap<String, String>) {
    for block in blocks {
        map.insert(block.id.clone(), page_id.to_string());
        collect_block_pages(&block.children, page_id, map);
    }
}
