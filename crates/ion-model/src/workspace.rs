//! Workspace tree behavior, derived index and JSON deserialization.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

use super::block::{Block, find_block_in, find_block_in_mut};
use super::database::{DataSource, DataSourceRef, Database};
use super::dto::{CommentDto, ParentDto};
use super::file::FileUpload;
use super::image_asset::ImageAsset;
use super::index::WorkspaceIndex;
use super::now_iso;
use super::page::{Page, WorkspaceError};
use super::property::{
    DateValue, OptionRef, PageProperty, Property, PropertyConfig, PropertyType, PropertyValue,
    SelectOption, StatusGroup, resolve_property, value_as_string,
};
use super::rich_text::RichText;
use super::search::SearchCacheCell;
use super::settings::WorkspaceSettings;
use super::view::{
    Filter, Sort, View, ViewConfig, ViewGroup, ViewType, compare_pages, matches_filter,
};
use std::sync::Arc;
/// The whole workspace: one JSON document on disk.
///
/// The private index is derived state: it is skipped by serde, rebuilt after
/// deserialization and after add/remove, and ignored by equality.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Workspace {
    pub name: String,
    pub pages: Vec<Page>,
    pub version: u64,
    /// Digest of the workspace content at `version`. Full replacements must
    /// carry the digest of the content they are based on (spec 0761).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub revision_digest: String,
    #[serde(default)]
    pub settings: WorkspaceSettings,
    #[serde(default)]
    pub databases: Vec<Database>,
    #[serde(default)]
    pub data_sources: Vec<DataSource>,
    #[serde(default)]
    pub views: Vec<View>,
    #[serde(default)]
    pub comments: Vec<CommentDto>,
    #[serde(default)]
    pub file_uploads: Vec<FileUpload>,
    /// Generic image assets: custom emoji now, covers/profile photos later.
    #[serde(default)]
    pub assets: Vec<ImageAsset>,
    #[serde(skip)]
    index: Arc<WorkspaceIndex>,
    #[serde(skip)]
    pub(crate) search_cache: SearchCacheCell,
}

/// Incremental remote confirmation after a save: workspace metadata without
/// pages, current page order, only pages changed since the caller's cursor and
/// a reset flag when a full snapshot is required (spec 0809).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceConfirmation {
    pub workspace_version: u64,
    pub revision_digest: String,
    pub collaboration_cursor: u64,
    pub reset_required: bool,
    pub metadata: Workspace,
    pub page_order: Vec<String>,
    pub pages: Vec<Page>,
    #[serde(default)]
    pub removed_pages: Vec<String>,
}

impl WorkspaceConfirmation {
    /// Reconstruct the confirmed workspace from the client's previous base and
    /// incremental confirmation payload. Returns `None` when required pages
    /// are missing (caller falls back to a full workspace snapshot).
    pub fn apply_to(&self, base: &Workspace) -> Option<Workspace> {
        if self.reset_required {
            return None;
        }
        let mut next = self.metadata.clone();
        let changed: std::collections::HashMap<&str, &Page> = self
            .pages
            .iter()
            .map(|page| (page.id.as_str(), page))
            .collect();
        let mut pages = Vec::with_capacity(self.page_order.len());
        for id in &self.page_order {
            let page = changed
                .get(id.as_str())
                .copied()
                .or_else(|| base.page(id))
                .cloned()?;
            pages.push(page);
        }
        for page in &self.pages {
            if !self.page_order.iter().any(|id| id == &page.id) {
                pages.push(page.clone());
            }
        }
        next.replace_pages(pages);
        next.version = self.workspace_version;
        next.revision_digest = self.revision_digest.clone();
        // Never trust a reconstructed workspace whose content does not match
        // the server's declared revision digest (spec 0820).
        if next.compute_revision_digest() != self.revision_digest {
            return None;
        }
        Some(next)
    }
}

impl PartialEq for Workspace {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.pages == other.pages
            && self.version == other.version
            && self.settings == other.settings
            && self.databases == other.databases
            && self.data_sources == other.data_sources
            && self.views == other.views
            && self.comments == other.comments
            && self.file_uploads == other.file_uploads
            && self.assets == other.assets
    }
}

impl Eq for Workspace {}

#[derive(Deserialize)]
struct WorkspaceData {
    name: String,
    pages: Vec<Page>,
    version: u64,
    #[serde(default)]
    revision_digest: String,
    #[serde(default)]
    settings: WorkspaceSettings,
    #[serde(default)]
    databases: Vec<Database>,
    #[serde(default)]
    data_sources: Vec<DataSource>,
    #[serde(default)]
    views: Vec<View>,
    #[serde(default)]
    comments: Vec<CommentDto>,
    #[serde(default)]
    file_uploads: Vec<FileUpload>,
    #[serde(default)]
    assets: Vec<ImageAsset>,
}

impl<'de> Deserialize<'de> for Workspace {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let data = WorkspaceData::deserialize(deserializer)?;
        let mut pages = data.pages;
        for page in &mut pages {
            page.normalize_blocks();
        }
        Ok(Self {
            index: Arc::new(WorkspaceIndex::build(&pages)),
            search_cache: SearchCacheCell::default(),
            name: data.name,
            pages,
            version: data.version,
            revision_digest: data.revision_digest,
            settings: data.settings,
            databases: data.databases,
            data_sources: data.data_sources,
            views: data.views,
            comments: data.comments,
            file_uploads: data.file_uploads,
            assets: data.assets,
        })
    }
}

impl Workspace {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            pages: Vec::new(),
            version: 0,
            revision_digest: String::new(),
            settings: WorkspaceSettings::default(),
            databases: Vec::new(),
            data_sources: Vec::new(),
            views: Vec::new(),
            comments: Vec::new(),
            file_uploads: Vec::new(),
            assets: Vec::new(),
            index: Arc::new(WorkspaceIndex::default()),
            search_cache: SearchCacheCell::default(),
        }
    }

    /// Rebuild a workspace from the normalized SQLite parts (spec-114).
    #[allow(clippy::too_many_arguments)]
    pub fn from_stored_parts(
        name: String,
        pages: Vec<Page>,
        version: u64,
        settings: WorkspaceSettings,
        databases: Vec<Database>,
        data_sources: Vec<DataSource>,
        views: Vec<View>,
        comments: Vec<CommentDto>,
        file_uploads: Vec<FileUpload>,
        assets: Vec<ImageAsset>,
    ) -> Self {
        Self {
            name,
            index: Arc::new(WorkspaceIndex::build(&pages)),
            pages,
            version,
            revision_digest: String::new(),
            settings,
            databases,
            data_sources,
            views,
            comments,
            file_uploads,
            assets,
            search_cache: SearchCacheCell::default(),
        }
    }

    /// Clear the legacy `"P"` icon default when it does not match the title's
    /// first letter, so old pages regain the title-letter fallback (spec-068).
    ///
    /// Also migrates the old `shape:<name>` page-icon prefix to the package
    /// prefix `icon:<name>`, so no legacy icon value reaches the renderer
    /// (spec-164). The name itself is resolved by the Material catalog.
    pub fn normalize_legacy_icons(&mut self) {
        for page in &mut self.pages {
            let first = page
                .title
                .chars()
                .next()
                .map(|ch| ch.to_uppercase().next())
                .unwrap_or(None);
            if page.icon == "P" && first != Some('P') {
                page.icon.clear();
            }
            if let Some(name) = page.icon.strip_prefix("shape:") {
                page.icon = format!("icon:{name}");
            }
        }
        self.normalize_subpage_lists();
    }

    /// Lifetime block usage of the whole workspace (spec-037).
    pub fn block_count(&self) -> u64 {
        self.pages.iter().map(Page::block_count).sum()
    }

    /// One image asset by id.
    pub fn asset(&self, id: &str) -> Option<&ImageAsset> {
        self.assets.iter().find(|asset| asset.id == id)
    }

    /// Insert or replace an image asset by id.
    pub fn upsert_asset(&mut self, asset: ImageAsset) {
        if let Some(existing) = self.assets.iter_mut().find(|item| item.id == asset.id) {
            *existing = asset;
        } else {
            self.assets.push(asset);
        }
    }

    /// Remove an image asset by id.
    pub fn remove_asset(&mut self, id: &str) {
        self.assets.retain(|asset| asset.id != id);
    }

    pub fn page(&self, id: &str) -> Option<&Page> {
        let position = if self.index.len() == self.pages.len() {
            self.index.position(id)
        } else {
            None
        };
        if let Some(position) = position
            && let Some(page) = self.pages.get(position)
            && page.id == id
        {
            return Some(page);
        }
        self.pages.iter().find(|p| p.id == id)
    }

    pub fn page_mut(&mut self, id: &str) -> Option<&mut Page> {
        self.search_cache.mark_dirty(id);
        self.page_mut_untracked(id)
    }

    /// A mutable page reference for rendering and other reads that may write
    /// text widgets but must not invalidate the search cache just because the
    /// page was drawn.
    pub fn page_mut_untracked(&mut self, id: &str) -> Option<&mut Page> {
        let position = if self.index.len() == self.pages.len() {
            self.index.position(id)
        } else {
            None
        };
        if let Some(position) = position
            && self.pages.get(position).is_some_and(|page| page.id == id)
        {
            return self.pages.get_mut(position);
        }
        self.pages.iter_mut().find(|p| p.id == id)
    }

    /// Find a block anywhere in the page tree.
    pub fn block(&self, id: &str) -> Option<&Block> {
        if let Some(page_id) = self.page_id_for_block(id)
            && let Some(page) = self.page(&page_id)
        {
            return find_block_in(&page.blocks, id);
        }
        None
    }

    /// Find a block anywhere in the page tree for mutation.
    pub fn block_mut(&mut self, id: &str) -> Option<&mut Block> {
        let page_id = self.page_id_for_block(id)?;
        self.search_cache.mark_dirty(&page_id);
        let page = self.page_mut_untracked(&page_id)?;
        find_block_in_mut(&mut page.blocks, id)
    }

    /// The page that contains a block.
    ///
    /// Uses the derived block→page map and verifies the hit against the actual
    /// tree, so a stale map falls back to the scan instead of returning a wrong
    /// page. Call [`Self::blocks_changed`] after a structural block change.
    pub fn page_id_for_block(&self, id: &str) -> Option<String> {
        if self.index.len() == self.pages.len()
            && let Some(candidate) = self.index.block_page(id)
            && self
                .page(candidate)
                .is_some_and(|page| find_block_in(&page.blocks, id).is_some())
        {
            return Some(candidate.to_string());
        }
        self.pages
            .iter()
            .find(|page| find_block_in(&page.blocks, id).is_some())
            .map(|page| page.id.clone())
    }

    /// Rebuild the derived block→page map after inserting, removing or moving
    /// blocks outside the page/page-tree methods.
    pub fn blocks_changed(&mut self) {
        let pages = &self.pages;
        Arc::make_mut(&mut self.index).rebuild_blocks(pages);
    }

    /// Remove a top-level image or append it to another editable page.
    pub fn relocate_image(&mut self, source: &str, id: &str, destination: Option<&str>) -> bool {
        if let Some(destination) = destination
            && (source == destination
                || !self
                    .page(destination)
                    .is_some_and(|page| !page.locked && !page.trashed && !page.archived))
        {
            return false;
        }
        let Some(page) = self
            .page_mut(source)
            .filter(|page| !page.locked && !page.trashed && !page.archived)
        else {
            return false;
        };
        let Some(index) = page
            .blocks
            .iter()
            .position(|block| block.id == id && block.kind == super::BlockKind::Image)
        else {
            return false;
        };
        let image = page.blocks.remove(index);
        if let Some(page) = destination.and_then(|destination| self.page_mut(destination)) {
            page.blocks.push(image);
        }
        self.blocks_changed();
        true
    }

    /// Direct children of a block, or the top-level blocks of a page id.
    pub fn block_children(&self, id: &str) -> Option<&[Block]> {
        if let Some(page) = self.page(id) {
            return Some(&page.blocks);
        }
        self.block(id).map(|block| block.children.as_slice())
    }

    /// Mutable direct children of a block, or a page's top-level blocks.
    pub fn block_children_mut(&mut self, id: &str) -> Option<&mut Vec<Block>> {
        if let Some(index) = self.pages.iter().position(|page| page.id == id) {
            return Some(&mut self.pages[index].blocks);
        }
        for page in &mut self.pages {
            if let Some(block) = find_block_in_mut(&mut page.blocks, id) {
                return Some(&mut block.children);
            }
        }
        None
    }

    pub fn database(&self, id: &str) -> Option<&Database> {
        self.databases.iter().find(|database| database.id == id)
    }

    pub fn database_mut(&mut self, id: &str) -> Option<&mut Database> {
        self.databases.iter_mut().find(|database| database.id == id)
    }

    pub fn data_source(&self, id: &str) -> Option<&DataSource> {
        self.data_sources
            .iter()
            .find(|data_source| data_source.id == id)
    }

    pub fn data_source_mut(&mut self, id: &str) -> Option<&mut DataSource> {
        self.data_sources
            .iter_mut()
            .find(|data_source| data_source.id == id)
    }

    /// The non-trashed inline database whose parent is `page_id`.
    pub fn database_for_page(&self, page_id: &str) -> Option<&Database> {
        self.databases.iter().find(|database| {
            !database.in_trash
                && matches!(
                    &database.parent,
                    ParentDto::Page { page_id: parent } if parent == page_id
                )
        })
    }

    /// The first active data source behind the database inline on `page_id`.
    pub fn data_source_for_page(&self, page_id: &str) -> Option<&DataSource> {
        let database = self.database_for_page(page_id)?;
        database.data_sources.iter().find_map(|reference| {
            self.data_source(&reference.id)
                .filter(|source| !source.in_trash)
        })
    }

    /// Mutable access to the first active data source behind `page_id`.
    pub fn data_source_for_page_mut(&mut self, page_id: &str) -> Option<&mut DataSource> {
        let data_source_id = self
            .database_for_page(page_id)?
            .data_sources
            .iter()
            .map(|reference| reference.id.clone())
            .find(|id| self.data_source(id).is_some_and(|source| !source.in_trash))?;
        self.data_source_mut(&data_source_id)
    }

    pub fn view(&self, id: &str) -> Option<&View> {
        self.views.iter().find(|view| view.id == id)
    }

    pub fn view_mut(&mut self, id: &str) -> Option<&mut View> {
        self.views.iter_mut().find(|view| view.id == id)
    }

    /// Normalize legacy inline table rows into typed databases and ensure the
    /// default views exist. Idempotent; intended for load boundaries, not
    /// per-frame rendering.
    pub fn ensure_inline_databases(&mut self) {
        self.ensure_data_sources();
        self.ensure_views();
    }

    /// Create one default table view per data source. Idempotent.
    pub fn ensure_views(&mut self) {
        for data_source in &self.data_sources {
            let view_id = format!("view-{}", data_source.id);
            if self.views.iter().any(|view| view.id == view_id) {
                continue;
            }
            let now = now_iso();
            self.views.push(View {
                id: view_id,
                parent: data_source.parent.clone(),
                data_source_id: Some(data_source.id.clone()),
                name: "Table".to_string(),
                r#type: ViewType::Table,
                filter: None,
                sorts: None,
                configuration: Some(ViewConfig::Table),
                created_time: now.clone(),
                created_by: None,
                last_edited_time: now,
                last_edited_by: None,
                url: String::new(),
            });
        }
    }

    /// Apply a view's filter and sorts to its data-source rows.
    pub fn query_view_rows(
        &self,
        view: &View,
        filter: Option<&Filter>,
        sorts: Option<&[Sort]>,
    ) -> Vec<Page> {
        let indices = self.query_view_row_indices(view, filter, sorts);
        let rows = self.view_rows(view);
        indices
            .into_iter()
            .map(|index| rows[index].clone())
            .collect()
    }

    /// The rows behind a view's data source.
    pub fn view_rows<'a>(&'a self, view: &View) -> &'a [Page] {
        let Some(data_source_id) = view.data_source_id.as_deref() else {
            return &[];
        };
        self.data_source(data_source_id)
            .map(|data_source| data_source.rows.as_slice())
            .unwrap_or(&[])
    }

    /// Filtered and sorted row indices, without cloning the rows.
    ///
    /// The caller materializes only the requested page window, so a large
    /// data source no longer clones every matching row before pagination.
    pub fn query_view_row_indices(
        &self,
        view: &View,
        filter: Option<&Filter>,
        sorts: Option<&[Sort]>,
    ) -> Vec<usize> {
        let Some(data_source_id) = view.data_source_id.as_deref() else {
            return Vec::new();
        };
        let Some(data_source) = self.data_source(data_source_id) else {
            return Vec::new();
        };
        let filter = filter.or(view.filter.as_ref());
        let sorts = sorts.or(view.sorts.as_deref());
        let mut indices: Vec<usize> = data_source
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| filter.is_none_or(|filter| matches_filter(data_source, row, filter)))
            .map(|(index, _)| index)
            .collect();
        if let Some(sorts) = sorts {
            indices.sort_by(|&a, &b| {
                compare_pages(
                    data_source,
                    &data_source.rows[a],
                    &data_source.rows[b],
                    sorts,
                )
            });
        }
        indices
    }

    pub fn group_view_rows(&self, view: &View, rows: &[Page]) -> Vec<ViewGroup> {
        self.group_rows_from(view, rows.iter())
    }

    /// Group a filtered index set without first cloning every row.
    pub fn group_view_rows_indices(&self, view: &View, indices: &[usize]) -> Vec<ViewGroup> {
        let Some(data_source_id) = view.data_source_id.as_deref() else {
            return Vec::new();
        };
        let Some(data_source) = self.data_source(data_source_id) else {
            return Vec::new();
        };
        self.group_rows_from(
            view,
            indices
                .iter()
                .filter_map(|&index| data_source.rows.get(index)),
        )
    }

    fn group_rows_from<'a>(
        &self,
        view: &View,
        rows: impl Iterator<Item = &'a Page>,
    ) -> Vec<ViewGroup> {
        let Some(data_source_id) = view.data_source_id.as_deref() else {
            return Vec::new();
        };
        let Some(data_source) = self.data_source(data_source_id) else {
            return Vec::new();
        };
        let Some(config) = view.configuration.as_ref() else {
            return Vec::new();
        };
        let property_name = match config {
            ViewConfig::Board { group_by } => group_by,
            ViewConfig::Calendar { date_property } | ViewConfig::Timeline { date_property } => {
                date_property
            }
            ViewConfig::Chart { x_property, .. } => x_property,
            _ => return Vec::new(),
        };
        let Some(property) = resolve_property(data_source, property_name) else {
            return Vec::new();
        };
        let mut groups: Vec<ViewGroup> = Vec::new();
        for row in rows {
            let value = row.properties.get(&property.id);
            let (name, color) = match value {
                Some(PageProperty {
                    value: PropertyValue::Status(Some(option)),
                    ..
                })
                | Some(PageProperty {
                    value: PropertyValue::Select(Some(option)),
                    ..
                }) => (option.name.clone(), option.color.clone()),
                Some(property) => (value_as_string(&property.value), "default".to_string()),
                None => ("No value".to_string(), "gray".to_string()),
            };
            if let Some(group) = groups.iter_mut().find(|group| group.name == name) {
                group.pages.push(row.clone());
            } else {
                let id = format!("{}-{}", view.id, name.to_lowercase().replace(' ', "-"));
                groups.push(ViewGroup {
                    id,
                    name,
                    color,
                    pages: vec![row.clone()],
                });
            }
        }
        groups
    }

    /// A page in the tree or a row inside a data source.
    pub fn page_or_row(&self, id: &str) -> Option<&Page> {
        self.page(id).or_else(|| {
            self.data_sources
                .iter()
                .flat_map(|data_source| data_source.rows.iter())
                .find(|page| page.id == id)
        })
    }

    pub fn page_or_row_mut(&mut self, id: &str) -> Option<&mut Page> {
        if let Some(index) = self.pages.iter().position(|page| page.id == id) {
            return Some(&mut self.pages[index]);
        }
        for data_source in &mut self.data_sources {
            if let Some(index) = data_source.rows.iter().position(|page| page.id == id) {
                return Some(&mut data_source.rows[index]);
            }
        }
        None
    }

    /// Create a default database/data source for pages that still use the
    /// legacy inline `TableRow` shape. Idempotent.
    pub fn ensure_data_sources(&mut self) {
        for page in &self.pages {
            if page.rows.is_empty() && page.title != "Tasks" {
                continue;
            }
            let database_id = format!("db-{}", page.id);
            let data_source_id = format!("ds-{}", page.id);
            if self
                .data_sources
                .iter()
                .any(|data_source| data_source.id == data_source_id)
            {
                continue;
            }

            let now = now_iso();
            let status_options = vec![
                SelectOption::new("opt-not-started", "Not started", "gray"),
                SelectOption::new("opt-in-progress", "In progress", "blue"),
                SelectOption::new("opt-done", "Done", "green"),
            ];
            let properties = BTreeMap::from([
                (
                    "title".to_string(),
                    Property::new("title", "Name", PropertyType::Title, PropertyConfig::None),
                ),
                (
                    "status".to_string(),
                    Property::new(
                        "status",
                        "Status",
                        PropertyType::Status,
                        PropertyConfig::Status {
                            default_option: Some("Not started".to_string()),
                            options: status_options.clone(),
                            groups: vec![
                                StatusGroup {
                                    id: "group-todo".to_string(),
                                    name: "To-do".to_string(),
                                    color: "gray".to_string(),
                                    option_ids: vec!["opt-not-started".to_string()],
                                },
                                StatusGroup {
                                    id: "group-progress".to_string(),
                                    name: "In progress".to_string(),
                                    color: "blue".to_string(),
                                    option_ids: vec!["opt-in-progress".to_string()],
                                },
                                StatusGroup {
                                    id: "group-complete".to_string(),
                                    name: "Complete".to_string(),
                                    color: "green".to_string(),
                                    option_ids: vec!["opt-done".to_string()],
                                },
                            ],
                        },
                    ),
                ),
                (
                    "assignee".to_string(),
                    Property::new(
                        "assignee",
                        "Assignee",
                        PropertyType::RichText,
                        PropertyConfig::None,
                    ),
                ),
                (
                    "due".to_string(),
                    Property::new("due", "Due", PropertyType::Date, PropertyConfig::None),
                ),
            ]);

            let rows = page
                .rows
                .iter()
                .map(|row| {
                    let mut row_page = Page::new(format!("row-{}", row.id), row.name.clone(), "R");
                    row_page.blocks.clear();
                    row_page.data_source_id = Some(data_source_id.clone());
                    let status_option = status_options
                        .iter()
                        .find(|option| option.name == row.status)
                        .cloned()
                        .unwrap_or_else(|| {
                            SelectOption::new(
                                format!("opt-{}", row.status.to_lowercase().replace(' ', "-")),
                                row.status.clone(),
                                "blue",
                            )
                        });
                    row_page.properties.insert(
                        "title".to_string(),
                        PageProperty::new(
                            "title",
                            PropertyType::Title,
                            PropertyValue::Title(vec![RichText::text(row.name.clone())]),
                        ),
                    );
                    row_page.properties.insert(
                        "status".to_string(),
                        PageProperty::new(
                            "status",
                            PropertyType::Status,
                            PropertyValue::Status(Some(OptionRef {
                                id: status_option.id,
                                name: status_option.name,
                                color: status_option.color,
                            })),
                        ),
                    );
                    row_page.properties.insert(
                        "assignee".to_string(),
                        PageProperty::new(
                            "assignee",
                            PropertyType::RichText,
                            PropertyValue::RichText(vec![RichText::text(row.assignee.clone())]),
                        ),
                    );
                    row_page.properties.insert(
                        "due".to_string(),
                        PageProperty::new(
                            "due",
                            PropertyType::Date,
                            PropertyValue::Date(Some(DateValue::new(row.due.clone()))),
                        ),
                    );
                    row_page
                })
                .collect();

            if self.database(&database_id).is_none() {
                self.databases.push(Database {
                    id: database_id.clone(),
                    title: vec![RichText::text(page.title.clone())],
                    data_sources: vec![DataSourceRef {
                        id: data_source_id.clone(),
                        name: page.title.clone(),
                    }],
                    parent: ParentDto::Page {
                        page_id: page.id.clone(),
                    },
                    is_inline: true,
                    created_time: now.clone(),
                    created_by: None,
                    last_edited_time: now.clone(),
                    last_edited_by: None,
                    in_trash: false,
                    url: String::new(),
                });
            }
            self.data_sources.push(DataSource {
                id: data_source_id.clone(),
                title: vec![RichText::text(page.title.clone())],
                properties,
                parent: ParentDto::Database {
                    database_id: database_id.clone(),
                },
                database_parent: ParentDto::Page {
                    page_id: page.id.clone(),
                },
                rows,
                created_time: now.clone(),
                created_by: None,
                last_edited_time: now,
                last_edited_by: None,
                in_trash: false,
            });
        }
        self.recompute_database_formulas();
    }

    pub fn add_page(&mut self, page: Page) -> Result<(), WorkspaceError> {
        if self.pages.iter().any(|p| p.id == page.id) {
            return Err(WorkspaceError::DuplicateId(page.id.clone()));
        }
        if let Some(parent) = page.parent.as_deref()
            && self.page(parent).is_none()
        {
            return Err(WorkspaceError::InvalidParent(parent.to_string()));
        }
        let page_id = page.id.clone();
        self.pages.push(page);
        self.index = Arc::new(WorkspaceIndex::build(&self.pages));
        self.search_cache.mark_dirty(&page_id);
        Ok(())
    }

    /// The page and every descendant, in workspace order.
    pub fn subtree_ids(&self, id: &str) -> Vec<String> {
        let mut doomed: HashSet<String> = HashSet::new();
        doomed.insert(id.to_string());
        loop {
            let before = doomed.len();
            for page in &self.pages {
                if let Some(parent) = page.parent.as_deref()
                    && doomed.contains(parent)
                {
                    doomed.insert(page.id.clone());
                }
            }
            if doomed.len() == before {
                break;
            }
        }
        self.pages
            .iter()
            .filter(|page| doomed.contains(&page.id))
            .map(|page| page.id.clone())
            .collect()
    }

    /// Move a page and its descendants to the trash without deleting their
    /// data, and remove their markers from every subpage list (spec-165).
    pub fn trash_page(&mut self, id: &str) -> Vec<String> {
        let ids = self.subtree_ids(id);
        if ids.is_empty() {
            return ids;
        }
        let doomed: HashSet<String> = ids.iter().cloned().collect();
        let affected: Vec<usize> = self
            .pages
            .iter()
            .enumerate()
            .filter_map(|(index, page)| {
                let trashed = doomed.contains(&page.id);
                let has_marker = page
                    .blocks
                    .iter()
                    .any(|block| block.kind.is_child_page() && doomed.contains(&block.text));
                (trashed || has_marker).then_some(index)
            })
            .collect();
        for index in affected {
            let page = &mut self.pages[index];
            if doomed.contains(&page.id) {
                page.trashed = true;
            }
            page.blocks
                .retain(|block| !(block.kind.is_child_page() && doomed.contains(&block.text)));
        }
        for page_id in &ids {
            self.search_cache.mark_dirty(page_id);
        }
        self.index = Arc::new(WorkspaceIndex::build(&self.pages));
        ids
    }

    /// Restore a trashed page and its descendants, automatically restoring
    /// trashed ancestors so no active page has a trashed parent, and recompose
    /// the `ChildPage` markers removed while the subtree was trashed
    /// (specs 0783/0822). Sibling subtrees remain trashed.
    pub fn restore_page(&mut self, id: &str) -> Vec<String> {
        let mut ids = self.subtree_ids(id);
        let mut seen: HashSet<String> = ids.iter().cloned().collect();
        let mut parent = self.page(id).and_then(|page| page.parent.clone());
        while let Some(parent_id) = parent {
            if !seen.insert(parent_id.clone()) {
                break;
            }
            let Some(parent_page) = self.page(&parent_id) else {
                break;
            };
            parent = parent_page.parent.clone();
            if parent_page.trashed {
                ids.push(parent_id);
            }
        }
        let restored: HashSet<String> = ids.iter().cloned().collect();
        let affected: Vec<usize> = self
            .pages
            .iter()
            .enumerate()
            .filter_map(|(index, page)| restored.contains(&page.id).then_some(index))
            .collect();
        for index in affected {
            self.pages[index].trashed = false;
        }
        let relationships: Vec<(String, String)> = self
            .pages
            .iter()
            .filter(|page| restored.contains(&page.id))
            .filter_map(|page| {
                page.parent
                    .as_ref()
                    .map(|parent| (parent.clone(), page.id.clone()))
            })
            .collect();
        for (parent_id, child_id) in relationships {
            let parent_exists = self.page(&parent_id).is_some();
            let has_marker = self.page(&parent_id).is_some_and(|parent| {
                parent
                    .blocks
                    .iter()
                    .any(|block| block.kind.is_child_page() && block.text == child_id)
            });
            if parent_exists && !has_marker {
                if let Some(parent) = self.page_mut(&parent_id) {
                    parent.append_subpage(&child_id);
                }
                self.search_cache.mark_dirty(&parent_id);
            }
        }
        for page_id in &ids {
            self.search_cache.mark_dirty(page_id);
        }
        ids
    }

    /// Ensure every existing child page has a marker in its parent's last
    /// subpage run. Idempotent, so it can run on every load (spec-165).
    pub fn normalize_subpage_lists(&mut self) {
        let pairs: Vec<(String, String)> = self
            .pages
            .iter()
            .filter_map(|page| {
                page.parent
                    .as_ref()
                    .map(|parent| (parent.clone(), page.id.clone()))
            })
            .collect();
        for (parent_id, child_id) in pairs {
            let has_marker = self.page(&parent_id).is_some_and(|parent| {
                parent
                    .blocks
                    .iter()
                    .any(|block| block.kind.is_child_page() && block.text == child_id)
            });
            if !has_marker && let Some(parent) = self.page_mut(&parent_id) {
                parent.append_subpage(&child_id);
                self.search_cache.mark_dirty(&parent_id);
            }
        }
    }

    /// Move a page under `parent` (or the root), refusing cycles. Subpage
    /// markers move with the page (spec-167).
    pub fn move_page(&mut self, id: &str, parent: Option<&str>) -> bool {
        if self.page(id).is_none() {
            return false;
        }
        if let Some(parent) = parent
            && (self.page(parent).is_none()
                || self.subtree_ids(id).iter().any(|page| page == parent))
        {
            return false;
        }
        self.remove_subpage_markers(id);
        if let Some(page) = self.page_mut(id) {
            page.parent = parent.map(str::to_string);
        }
        if let Some(parent) = parent
            && let Some(parent_page) = self.page_mut(parent)
        {
            parent_page.append_subpage(id);
        }
        self.index = Arc::new(WorkspaceIndex::build(&self.pages));
        true
    }

    /// Remove every subpage marker that points at `page_id`. Pages without a
    /// matching marker are left untouched so copy-on-write page handles remain
    /// shared with the previous persisted snapshot.
    pub fn remove_subpage_markers(&mut self, page_id: &str) {
        let affected: Vec<usize> = self
            .pages
            .iter()
            .enumerate()
            .filter_map(|(index, page)| {
                page.blocks
                    .iter()
                    .any(|block| block.kind.is_child_page() && block.text == page_id)
                    .then_some(index)
            })
            .collect();
        for index in affected {
            self.pages[index]
                .blocks
                .retain(|block| !(block.kind.is_child_page() && block.text == page_id));
        }
    }

    /// Remove a page and every descendant, returning all removed ids.
    pub fn remove_page(&mut self, id: &str) -> Result<Vec<String>, WorkspaceError> {
        if self.page(id).is_none() {
            return Err(WorkspaceError::NotFound(id.to_string()));
        }
        self.remove_subpage_markers(id);
        let mut doomed: HashSet<String> = HashSet::new();
        doomed.insert(id.to_string());
        loop {
            let before = doomed.len();
            for page in &self.pages {
                if let Some(parent) = page.parent.as_deref()
                    && doomed.contains(parent)
                {
                    doomed.insert(page.id.clone());
                }
            }
            if doomed.len() == before {
                break;
            }
        }
        let removed: Vec<String> = self
            .pages
            .iter()
            .filter(|p| doomed.contains(&p.id))
            .map(|p| p.id.clone())
            .collect();
        self.pages.retain(|p| !doomed.contains(&p.id));
        self.index = Arc::new(WorkspaceIndex::build(&self.pages));
        for page_id in &removed {
            self.search_cache.remove(page_id);
        }
        Ok(removed)
    }

    pub fn children(&self, parent: Option<&str>) -> Vec<&Page> {
        if self.index.len() == self.pages.len() {
            let ids = self.index.children(parent);
            let mut children = Vec::with_capacity(ids.len());
            for id in ids {
                if let Some(page) = self.page(id) {
                    children.push(page);
                }
            }
            if children.len() == ids.len() {
                return children;
            }
        }
        self.pages
            .iter()
            .filter(|p| p.parent.as_deref() == parent)
            .collect()
    }

    /// Titles from the root page down to (and including) the given page.
    pub fn breadcrumbs(&self, id: &str) -> Vec<String> {
        let mut chain = Vec::new();
        let mut visited = HashSet::new();
        let mut cursor = Some(id.to_string());
        while let Some(current) = cursor {
            if !visited.insert(current.clone()) {
                break;
            }
            match self.page(&current) {
                Some(page) => {
                    chain.push(page.title.clone());
                    cursor = page.parent.clone();
                }
                None => break,
            }
        }
        chain.reverse();
        chain
    }

    pub fn favorites(&self) -> Vec<&Page> {
        self.pages
            .iter()
            .filter(|page| page.favorite && !page.archived && !page.trashed)
            .collect()
    }

    pub fn bump_version(&mut self) {
        self.version = self.version.saturating_add(1);
        self.sync_revision_digest();
    }

    /// Deterministic digest of the workspace content and version. The digest
    /// field itself is excluded so recomputation is idempotent.
    pub fn compute_revision_digest(&self) -> String {
        let mut copy = self.clone();
        copy.revision_digest.clear();
        let bytes = serde_json::to_vec(&copy).unwrap_or_default();
        let digest = Sha256::digest(&bytes);
        format!("{:x}", digest)
    }

    /// Refresh `revision_digest` after content or version changes.
    pub fn sync_revision_digest(&mut self) {
        self.revision_digest = self.compute_revision_digest();
    }

    /// Keep only the pages selected by `keep` and rebuild the derived index.
    ///
    /// Used by the server's principal-aware workspace projection. The search
    /// cache is reset because it indexed the removed pages.
    pub fn retain_pages(&mut self, keep: impl Fn(&Page) -> bool) {
        self.pages.retain(keep);
        self.index = Arc::new(WorkspaceIndex::build(&self.pages));
        self.search_cache = SearchCacheCell::default();
    }

    /// Replace the page list and rebuild the derived index (spec 0761).
    pub fn replace_pages(&mut self, pages: Vec<Page>) {
        self.pages = pages;
        self.index = Arc::new(WorkspaceIndex::build(&self.pages));
        self.search_cache = SearchCacheCell::default();
    }
}
