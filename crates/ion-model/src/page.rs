//! Pages, summaries, drafts and workspace invariant errors.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use super::block::{Block, BlockKind, count_blocks};
use super::comment::Comment;
use super::database::TableRow;
use super::now_label;
use super::property::PageProperty;

pub use super::dto::page::{PageDraft, PageSummary, SearchResult};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoverDesign {
    Image(Box<super::image_asset::ImageAsset>),
    Gradient(CoverGradient),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverGradient {
    pub start: [u8; 3],
    pub end: [u8; 3],
    pub angle: u16,
}

const fn center_cover() -> u16 {
    500
}

/// Typography choices saved with a page.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageFont {
    #[default]
    Default,
    Serif,
    Mono,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageAppearance {
    pub font: PageFont,
    pub small_text: bool,
    pub full_width: bool,
}

impl PageAppearance {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A page in the workspace tree. Snapshots share page data until it is edited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Page(Arc<PageData>);

impl Deref for Page {
    type Target = PageData;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Page {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

/// Serialized fields of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageData {
    pub id: String,
    /// Optimistic page edit token used by full-page PATCH requests. The server
    /// increments it on each accepted page mutation (spec 0779).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub edit_revision: u64,
    pub title: String,
    pub icon: String,
    pub parent: Option<String>,
    pub favorite: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub available_offline: bool,
    #[serde(default)]
    pub show_toc: bool,
    #[serde(default, skip_serializing_if = "PageAppearance::is_default")]
    pub appearance: PageAppearance,
    #[serde(default)]
    pub discussions: bool,
    #[serde(default)]
    pub inline_comments: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub trashed: bool,
    /// Optional workspace image asset id for the page cover (spec-170).
    #[serde(default)]
    pub cover: Option<String>,
    // New covers travel with their page so a regular page edit persists them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_design: Option<CoverDesign>,
    #[serde(default = "center_cover")]
    pub cover_focus: u16,
    #[serde(default)]
    pub comments: Vec<Comment>,
    pub blocks: Vec<Block>,
    pub rows: Vec<TableRow>,
    #[serde(default)]
    pub data_source_id: Option<String>,
    #[serde(default)]
    pub properties: std::collections::BTreeMap<String, PageProperty>,
    #[serde(default = "default_created_by")]
    pub created_by: String,
    pub updated_at: String,
}

fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}

fn default_created_by() -> String {
    "Workspace Owner".to_string()
}

impl Page {
    /// Whether page content (title and blocks) may be edited by any input.
    pub fn editable(&self) -> bool {
        !self.locked && !self.trashed && !self.archived
    }

    /// True when two page handles share the same immutable snapshot payload.
    /// Used by workspace diffing to skip unchanged pages without deep equality
    /// or serialization.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Compare page content while ignoring the server-owned edit token.
    pub fn same_content_ignoring_revision(&self, other: &Self) -> bool {
        if self.ptr_eq(other) {
            return true;
        }
        let mut left = (**self).clone();
        left.edit_revision = other.edit_revision;
        left == **other
    }

    pub fn new(id: impl Into<String>, title: impl Into<String>, icon: impl Into<String>) -> Self {
        let id = id.into();
        Self(Arc::new(PageData {
            blocks: vec![Block::new(format!("{id}-b0"), BlockKind::Paragraph, "")],
            id,
            edit_revision: 0,
            title: title.into(),
            icon: icon.into(),
            parent: None,
            favorite: false,
            locked: false,
            available_offline: false,
            show_toc: false,
            appearance: PageAppearance::default(),
            discussions: false,
            inline_comments: false,
            archived: false,
            trashed: false,
            cover: None,
            cover_design: None,
            cover_focus: center_cover(),
            comments: Vec::new(),
            rows: Vec::new(),
            data_source_id: None,
            properties: std::collections::BTreeMap::new(),
            created_by: default_created_by(),
            updated_at: now_label(),
        }))
    }

    /// Lifetime block usage of this page: the page itself counts as one block,
    /// plus every nested block (spec-037).
    pub fn block_count(&self) -> u64 {
        1 + count_blocks(&self.blocks)
    }

    /// Non-empty headings, in page order (used by the table of contents).
    pub fn headings(&self) -> Vec<&Block> {
        self.blocks
            .iter()
            .filter(|block| block.kind.is_heading() && !block.plain_text().trim().is_empty())
            .collect()
    }

    /// True when the page has any prose block, table row or comment. An empty
    /// paragraph is not content, so the sidebar can show the blank document
    /// glyph (spec-170).
    pub fn has_content(&self) -> bool {
        !self.rows.is_empty()
            || !self.comments.is_empty()
            || self.blocks.iter().any(|block| {
                !block.kind.is_child_page()
                    && !block.kind.is_divider()
                    && !block.plain_text().trim().is_empty()
            })
    }

    /// All block text joined into one searchable string. Child-page marker
    /// blocks store a page id, not prose, so they never contribute (spec-165).
    pub fn plain_text(&self) -> String {
        self.plain_text_chars().collect()
    }

    /// Return at most the specified number of Unicode scalar values.
    pub fn plain_text_prefix(&self, max_chars: usize) -> String {
        self.plain_text_chars().take(max_chars).collect()
    }

    fn plain_text_chars(&self) -> impl Iterator<Item = char> {
        self.blocks
            .iter()
            .filter(|block| !block.kind.is_divider() && !block.kind.is_child_page())
            .filter_map(|block| {
                let mut fragments = block
                    .plain_text_fragments()
                    .filter(|fragment| !fragment.is_empty())
                    .peekable();
                fragments.peek()?;
                Some(fragments.flat_map(str::chars))
            })
            .enumerate()
            .flat_map(|(index, chars)| (index > 0).then_some(' ').into_iter().chain(chars))
    }

    /// Append a subpage marker after the current last block.
    ///
    /// Consecutive markers render as one subpage list; a normal block inserted
    /// after them ends that run, so the next marker starts a new list
    /// (spec-165).
    pub fn append_subpage(&mut self, child_id: &str) {
        let block_id = format!("{}-sub-{}", self.id, child_id);
        self.blocks
            .push(Block::new(block_id, BlockKind::ChildPage, child_id));
    }

    /// Normalize legacy `text` blocks into rich text and recurse into children.
    pub fn normalize_blocks(&mut self) {
        for block in &mut self.blocks {
            block.normalize();
        }
    }
}

/// Errors raised by workspace invariants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceError {
    DuplicateId(String),
    NotFound(String),
    InvalidParent(String),
}

impl fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorkspaceError::DuplicateId(id) => write!(f, "duplicate page id: {id}"),
            WorkspaceError::NotFound(id) => write!(f, "page not found: {id}"),
            WorkspaceError::InvalidParent(id) => write!(f, "unknown parent page: {id}"),
        }
    }
}

impl std::error::Error for WorkspaceError {}
