//! Page summary, search hit and create-page request wire shapes (spec-376).

use serde::{Deserialize, Serialize};

use super::super::page::Page;

/// A lightweight page description for lists and sidebars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSummary {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub parent: Option<String>,
    pub favorite: bool,
}

/// A ranked search hit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub page_id: String,
    pub page_title: String,
    pub snippet: String,
    pub score: u32,
}

/// The create-page request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageDraft {
    pub title: String,
    pub icon: String,
    pub parent: Option<String>,
}

impl Page {
    /// Project a page to its list/sidebar summary shape.
    pub fn summary(&self) -> PageSummary {
        PageSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            icon: self.icon.clone(),
            parent: self.parent.clone(),
            favorite: self.favorite,
        }
    }
}
