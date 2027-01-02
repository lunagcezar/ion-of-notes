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

/// Explicit user choice for a detected edit conflict, shared by conventional
/// and encrypted editors (spec 0810).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    /// Keep the local draft (copying it to a new page where in-place
    /// overwrite is not allowed).
    KeepLocal,
    /// Keep the confirmed remote version and discard only conflicted local
    /// values.
    KeepRemote,
    /// Preserve the local draft as an independent new page/record.
    SaveAsCopy,
}

/// Shared conflict policy consumed by conventional and E2EE editors.
pub struct ConflictPolicy;

impl ConflictPolicy {
    pub fn autosave_allowed(conflicts: &[WorkspaceConflict]) -> bool {
        conflicts.is_empty()
    }

    pub fn requires_explicit_choice(conflicts: &[WorkspaceConflict]) -> bool {
        !Self::autosave_allowed(conflicts)
    }

    pub fn resolution_preserves_local_draft(resolution: ConflictResolution) -> bool {
        matches!(
            resolution,
            ConflictResolution::KeepLocal | ConflictResolution::SaveAsCopy
        )
    }

    pub fn resolution_overwrites_remote_in_place(resolution: ConflictResolution) -> bool {
        matches!(resolution, ConflictResolution::KeepLocal)
    }

    /// Save-as-copy is meaningful only when at least one conflicted page exists
    /// locally to preserve as an independent copy (R33-10, spec 0849).
    pub fn save_as_copy_supported(conflicts: &[WorkspaceConflict], local: &Workspace) -> bool {
        conflicts.iter().any(|conflict| match conflict.target() {
            ConflictTarget::PageTitle(id)
            | ConflictTarget::PageIcon(id)
            | ConflictTarget::PageParent(id)
            | ConflictTarget::PageDeleted(id)
            | ConflictTarget::PageField { page_id: id, .. }
            | ConflictTarget::PageBlock { page_id: id, .. }
            | ConflictTarget::PageProperty { page_id: id, .. }
            | ConflictTarget::PageEntity { page_id: id, .. } => local.page(&id).is_some(),
            ConflictTarget::PageCreated(id) => local.page(&id).is_some(),
            _ => false,
        })
    }
}

/// Shared entity-change plan derived once from copy-on-write workspace
/// snapshots and consumed by revision bumping, persistence scoping and cache
/// invalidation (spec 0805).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceMutationPlan {
    pub changed_pages: Vec<String>,
    pub removed_pages: Vec<String>,
    pub order_changed: bool,
    pub metadata_changed: bool,
}

impl WorkspaceMutationPlan {
    /// Compare one committed baseline with the current workspace. Unchanged
    /// pages share their copy-on-write handles and are detected without
    /// comparing their full content.
    pub fn between(before: &Workspace, after: &Workspace) -> Self {
        let changes = before.changes_since(after);
        let order_changed = before.pages.len() == after.pages.len()
            && before
                .pages
                .iter()
                .map(|page| page.id.as_str())
                .ne(after.pages.iter().map(|page| page.id.as_str()));
        let metadata_changed = before.name != after.name
            || before.settings != after.settings
            || before.comments != after.comments
            || before.databases != after.databases
            || before.data_sources != after.data_sources
            || before.views != after.views
            || before.file_uploads != after.file_uploads
            || before.assets != after.assets;
        Self {
            changed_pages: changes.changed_pages,
            removed_pages: changes.removed_pages,
            order_changed,
            metadata_changed,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changed_pages.is_empty()
            && self.removed_pages.is_empty()
            && !self.order_changed
            && !self.metadata_changed
    }

    pub fn is_structural(&self) -> bool {
        !self.removed_pages.is_empty() || self.order_changed || self.changed_pages.len() > 1
    }
}

/// One field or entity where local and confirmed edits changed differently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceConflict {
    pub resource: String,
    pub field: String,
}

/// Typed conflict target used consistently by UI projection, accessibility,
/// resolution capability and tests (R33-10, spec 0849).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictTarget {
    WorkspaceName,
    WorkspaceSettings,
    WorkspaceOrder,
    WorkspaceCollection {
        resource: String,
        key: String,
        deleted: bool,
    },
    PageTitle(String),
    PageIcon(String),
    PageParent(String),
    PageDeleted(String),
    PageCreated(String),
    PageField {
        page_id: String,
        field: String,
    },
    PageBlock {
        page_id: String,
        block_id: String,
        deleted: bool,
    },
    PageProperty {
        page_id: String,
        property: String,
    },
    PageEntity {
        page_id: String,
        key: String,
        deleted: bool,
    },
    Unknown {
        resource: String,
        field: String,
    },
}

impl WorkspaceConflict {
    pub fn target(&self) -> ConflictTarget {
        if self.resource == "workspace" {
            return match self.field.as_str() {
                "name" => ConflictTarget::WorkspaceName,
                "settings" => ConflictTarget::WorkspaceSettings,
                _ => ConflictTarget::Unknown {
                    resource: self.resource.clone(),
                    field: self.field.clone(),
                },
            };
        }
        if self.resource == "workspace.pages" && self.field == "order" {
            return ConflictTarget::WorkspaceOrder;
        }
        if matches!(
            self.resource.as_str(),
            "workspace.comments"
                | "workspace.databases"
                | "workspace.data_sources"
                | "workspace.views"
                | "workspace.file_uploads"
                | "workspace.assets"
        ) {
            let deleted = self.field.ends_with(":deleted");
            let key = self
                .field
                .strip_suffix(":deleted")
                .unwrap_or(&self.field)
                .to_string();
            return ConflictTarget::WorkspaceCollection {
                resource: self.resource.clone(),
                key,
                deleted,
            };
        }
        if let Some(page_id) = self.resource.strip_prefix("page.") {
            let page_id = page_id.to_string();
            return match self.field.as_str() {
                "title" => ConflictTarget::PageTitle(page_id),
                "icon" => ConflictTarget::PageIcon(page_id),
                "parent" => ConflictTarget::PageParent(page_id),
                "deleted" => ConflictTarget::PageDeleted(page_id),
                "created" => ConflictTarget::PageCreated(page_id),
                _ => {
                    if let Some(block) = self.field.strip_prefix("block.") {
                        let deleted = block.ends_with(":deleted");
                        ConflictTarget::PageBlock {
                            page_id,
                            block_id: block.strip_suffix(":deleted").unwrap_or(block).to_string(),
                            deleted,
                        }
                    } else if let Some(property) = self.field.strip_prefix("properties.") {
                        ConflictTarget::PageProperty {
                            page_id,
                            property: property.to_string(),
                        }
                    } else if matches!(
                        self.field.as_str(),
                        "favorite"
                            | "locked"
                            | "available_offline"
                            | "show_toc"
                            | "appearance"
                            | "discussions"
                            | "inline_comments"
                            | "archived"
                            | "trashed"
                            | "cover"
                            | "cover_design"
                            | "cover_focus"
                            | "data_source_id"
                            | "created_by"
                            | "updated_at"
                    ) {
                        ConflictTarget::PageField {
                            page_id,
                            field: self.field.clone(),
                        }
                    } else {
                        let deleted = self.field.ends_with(":deleted");
                        ConflictTarget::PageEntity {
                            page_id,
                            key: self
                                .field
                                .strip_suffix(":deleted")
                                .unwrap_or(&self.field)
                                .to_string(),
                            deleted,
                        }
                    }
                }
            };
        }
        ConflictTarget::Unknown {
            resource: self.resource.clone(),
            field: self.field.clone(),
        }
    }

    /// Human-readable local/remote values for comparison UI and accessibility.
    /// Uses the typed target so new page fields/properties never fall back to
    /// an unrelated title value.
    pub fn comparison_values(&self, local: &Workspace, remote: &Workspace) -> (String, String) {
        let deleted = "(deleted)";
        let page_value = |workspace: &Workspace, page_id: &str, field: &str| {
            workspace
                .page(page_id)
                .map(|page| page_field_display(page, field))
                .unwrap_or_else(|| deleted.to_string())
        };
        match self.target() {
            ConflictTarget::WorkspaceName => (local.name.clone(), remote.name.clone()),
            ConflictTarget::WorkspaceSettings => (
                settings_difference_display(&local.settings, &remote.settings, true),
                settings_difference_display(&local.settings, &remote.settings, false),
            ),
            ConflictTarget::WorkspaceOrder => {
                (page_order_display(local), page_order_display(remote))
            }
            ConflictTarget::WorkspaceCollection {
                ref resource,
                ref key,
                ..
            } => (
                collection_entity_display(local, resource, key),
                collection_entity_display(remote, resource, key),
            ),
            ConflictTarget::PageTitle(id) => (
                page_value(local, &id, "title"),
                page_value(remote, &id, "title"),
            ),
            ConflictTarget::PageIcon(id) => (
                page_value(local, &id, "icon"),
                page_value(remote, &id, "icon"),
            ),
            ConflictTarget::PageParent(id) => {
                (parent_display(local, &id), parent_display(remote, &id))
            }
            ConflictTarget::PageField { page_id, field } => (
                page_value(local, &page_id, &field),
                page_value(remote, &page_id, &field),
            ),
            ConflictTarget::PageDeleted(id)
            | ConflictTarget::PageCreated(id)
            | ConflictTarget::PageEntity { page_id: id, .. } => {
                if let ConflictTarget::PageEntity { ref key, .. } = self.target() {
                    let display = |workspace: &Workspace| {
                        workspace
                            .page(&id)
                            .and_then(|page| entity_display(page, key))
                            .unwrap_or_else(|| deleted.to_string())
                    };
                    (display(local), display(remote))
                } else {
                    let display = |workspace: &Workspace| {
                        workspace
                            .page(&id)
                            .map(|page| page.title.clone())
                            .unwrap_or_else(|| deleted.to_string())
                    };
                    (display(local), display(remote))
                }
            }
            ConflictTarget::PageBlock {
                ref page_id,
                ref block_id,
                ..
            } => {
                let display = |workspace: &Workspace| {
                    workspace
                        .page(page_id)
                        .and_then(|page| find_block(&page.blocks, block_id))
                        .map(|block| block.text.clone())
                        .unwrap_or_else(|| deleted.to_string())
                };
                (display(local), display(remote))
            }
            ConflictTarget::PageProperty {
                ref page_id,
                ref property,
            } => {
                let display = |workspace: &Workspace| {
                    workspace
                        .page(page_id)
                        .and_then(|page| page.properties.get(property))
                        .and_then(|value| serde_json::to_string(value).ok())
                        .unwrap_or_else(|| "(none)".to_string())
                };
                (display(local), display(remote))
            }
            ConflictTarget::Unknown { .. } => ("(changed)".to_string(), "(changed)".to_string()),
        }
    }
}

fn page_field_display(page: &super::Page, field: &str) -> String {
    if field == "parent" {
        return page.parent.clone().unwrap_or_else(|| "(root)".to_string());
    }
    let value = serde_json::to_value(page).ok();
    let Some(value) = value.and_then(|value| value.get(field).cloned()) else {
        return "(none)".to_string();
    };
    match value {
        serde_json::Value::Null => "(none)".to_string(),
        serde_json::Value::String(text) => text,
        serde_json::Value::Bool(flag) => flag.to_string(),
        serde_json::Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

fn parent_display(workspace: &Workspace, page_id: &str) -> String {
    let Some(page) = workspace.page(page_id) else {
        return "(deleted)".to_string();
    };
    match page.parent.as_deref() {
        None => "(root)".to_string(),
        Some(parent) => workspace
            .page(parent)
            .map(|page| page.title.clone())
            .unwrap_or_else(|| format!("(missing: {parent})")),
    }
}

fn page_order_display(workspace: &Workspace) -> String {
    workspace
        .pages
        .iter()
        .map(|page| page.title.clone())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn settings_difference_display<T: serde::Serialize>(
    settings: &T,
    other: &T,
    local_side: bool,
) -> String {
    let left = serde_json::to_value(settings).unwrap_or(serde_json::Value::Null);
    let right = serde_json::to_value(other).unwrap_or(serde_json::Value::Null);
    match (&left, &right) {
        (serde_json::Value::Object(left_map), serde_json::Value::Object(right_map)) => {
            let source = if local_side { left_map } else { right_map };
            let keys: Vec<&String> = left_map
                .keys()
                .chain(right_map.keys())
                .filter(|key| left_map.get(*key) != right_map.get(*key))
                .collect();
            let mut keys_unique = keys;
            keys_unique.sort();
            keys_unique.dedup();
            if keys_unique.is_empty() {
                return "(unchanged)".to_string();
            }
            keys_unique
                .into_iter()
                .map(|key| {
                    format!(
                        "{key}={}",
                        source
                            .get(key)
                            .map_or_else(|| "(none)".to_string(), |value| value.to_string())
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        }
        _ if left_side_equal(&left, &right, local_side) => "(unchanged)".to_string(),
        _ => serde_json::to_string(&left).unwrap_or_default(),
    }
}

fn left_side_equal(left: &serde_json::Value, right: &serde_json::Value, local_side: bool) -> bool {
    left == right || !local_side && right != left
}

fn collection_entity_display(workspace: &Workspace, resource: &str, key: &str) -> String {
    let value = match resource {
        "workspace.comments" => serde_json::to_value(&workspace.comments).ok(),
        "workspace.databases" => serde_json::to_value(&workspace.databases).ok(),
        "workspace.data_sources" => serde_json::to_value(&workspace.data_sources).ok(),
        "workspace.views" => serde_json::to_value(&workspace.views).ok(),
        "workspace.file_uploads" => serde_json::to_value(&workspace.file_uploads).ok(),
        "workspace.assets" => serde_json::to_value(&workspace.assets).ok(),
        _ => None,
    };
    value
        .and_then(|value| value.as_array().cloned())
        .and_then(|items| {
            items
                .into_iter()
                .find(|item| item.get("id").and_then(|id| id.as_str()) == Some(key))
        })
        .map_or_else(|| "(deleted)".to_string(), |item| item.to_string())
}

fn entity_display(page: &super::Page, key: &str) -> Option<String> {
    for collection in [
        serde_json::to_value(&page.comments).ok()?,
        serde_json::to_value(&page.rows).ok()?,
    ] {
        if let Some(item) = collection.as_array().and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(|id| id.as_str()) == Some(key))
        }) {
            return Some(item.to_string());
        }
    }
    None
}

/// Result of a three-way confirmation reconciliation (spec 0777).
#[derive(Debug, Clone)]
pub enum ReconciliationResult {
    Merged(Workspace),
    Conflict {
        draft: Workspace,
        conflicts: Vec<WorkspaceConflict>,
    },
}

/// Outcome of one confirmation reconciliation with explicit conflict reporting.
#[derive(Debug, Clone)]
pub struct ConfirmationOutcome {
    pub workspace: Workspace,
    pub conflicts: Vec<WorkspaceConflict>,
}

/// Snapshot context preserved while an unresolved confirmation conflict waits
/// for an explicit user decision (spec 0825).
#[derive(Debug, Clone)]
pub struct ConfirmationConflictContext {
    pub base: Workspace,
    pub local: Workspace,
    pub remote: Workspace,
    pub remote_revision: u64,
}

/// Merge newly observed conflicts while normalizing superseded transitions
/// for the same resource (R33-05, spec 0848): page/block deletion replaces
/// prior field conflicts, repeated field conflicts replace themselves, and
/// unrelated unresolved conflicts remain intact.
fn merge_conflict_updates(existing: &mut Vec<WorkspaceConflict>, incoming: &[WorkspaceConflict]) {
    for conflict in incoming {
        if conflict.resource.starts_with("page.") {
            if conflict.field == "deleted" || conflict.field == "created" {
                existing.retain(|current| current.resource != conflict.resource);
            } else if let Some(block) = conflict.field.strip_prefix("block.") {
                let base = block.strip_suffix(":deleted").unwrap_or(block);
                let plain = format!("block.{base}");
                let deleted = format!("block.{base}:deleted");
                existing.retain(|current| {
                    !(current.resource == conflict.resource
                        && (current.field == plain || current.field == deleted))
                });
            } else {
                existing.retain(|current| {
                    !(current.resource == conflict.resource && current.field == conflict.field)
                });
            }
        } else {
            existing.retain(|current| {
                !(current.resource == conflict.resource && current.field == conflict.field)
            });
        }
        if !existing.contains(conflict) {
            existing.push(conflict.clone());
        }
    }
}

/// Shared three-way confirmation controller. It is the single path for merging
/// an authoritative server snapshot with pending local edits and records the
/// latest conflicts for diagnostics, UI and benchmarks (spec 0785).
///
/// Conflicts are persistent edit state: repeated confirmations update the
/// remote version but never clear an unresolved conflict implicitly (spec 0825).
#[derive(Debug, Clone, Default)]
pub struct ConfirmationController {
    conflicts: Vec<WorkspaceConflict>,
    context: Option<ConfirmationConflictContext>,
}

impl ConfirmationController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn confirm(
        &mut self,
        base: &Workspace,
        local: &Workspace,
        confirmed: &Workspace,
    ) -> ConfirmationOutcome {
        match reconcile_workspace_confirmation_result(base, local, confirmed) {
            ReconciliationResult::Merged(workspace) => {
                if let Some(context) = &mut self.context {
                    context.local = local.clone();
                    context.remote = confirmed.clone();
                    context.remote_revision = confirmed.version;
                    ConfirmationOutcome {
                        workspace,
                        conflicts: self.conflicts.clone(),
                    }
                } else {
                    self.conflicts.clear();
                    ConfirmationOutcome {
                        workspace,
                        conflicts: Vec::new(),
                    }
                }
            }
            ReconciliationResult::Conflict { draft, conflicts } => {
                merge_conflict_updates(&mut self.conflicts, &conflicts);
                if let Some(context) = &mut self.context {
                    context.local = local.clone();
                    context.remote = confirmed.clone();
                    context.remote_revision = confirmed.version;
                } else {
                    self.context = Some(ConfirmationConflictContext {
                        base: base.clone(),
                        local: local.clone(),
                        remote: confirmed.clone(),
                        remote_revision: confirmed.version,
                    });
                }
                ConfirmationOutcome {
                    workspace: draft,
                    conflicts: self.conflicts.clone(),
                }
            }
        }
    }

    pub fn conflicts(&self) -> &[WorkspaceConflict] {
        &self.conflicts
    }

    pub fn conflict_context(&self) -> Option<&ConfirmationConflictContext> {
        self.context.as_ref()
    }

    pub fn has_conflicts(&self) -> bool {
        !self.conflicts.is_empty()
    }

    /// Clear the explicit conflict state after the user chooses how to resolve
    /// it, allowing the now-explicit save to proceed (spec 0799/0825).
    pub fn clear_conflicts(&mut self) {
        self.conflicts.clear();
        self.context = None;
    }
}

fn merge_value<T: Clone + PartialEq>(
    base: &T,
    local: &T,
    confirmed: &T,
    resource: &str,
    field: &str,
    conflicts: &mut Vec<WorkspaceConflict>,
) -> T {
    if local == base {
        confirmed.clone()
    } else if confirmed == base || local == confirmed {
        local.clone()
    } else {
        conflicts.push(WorkspaceConflict {
            resource: resource.to_string(),
            field: field.to_string(),
        });
        local.clone()
    }
}

/// Merge three ordered ID lists while only keeping items alive in the merged
/// item map. A side that did not reorder existing items never blocks the other
/// side's order; independent insertions are anchored near their neighbours; and
/// incompatible base-item reorders report a structural conflict and keep the
/// local order (spec 0798).
fn merge_order(
    base_order: &[String],
    local_order: &[String],
    confirmed_order: &[String],
    alive: &std::collections::HashSet<String>,
    resource: &str,
    conflicts: &mut Vec<WorkspaceConflict>,
) -> Vec<String> {
    let filter_alive = |order: &[String]| -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        order
            .iter()
            .filter(|id| alive.contains(*id) && seen.insert((*id).clone()))
            .cloned()
            .collect()
    };
    let base = filter_alive(base_order);
    let local = filter_alive(local_order);
    let confirmed = filter_alive(confirmed_order);
    let order = if local == confirmed {
        local
    } else if local == base {
        confirmed
    } else if confirmed == base {
        local
    } else {
        let base_common: Vec<String> = base
            .iter()
            .filter(|id| alive.contains(*id))
            .cloned()
            .collect();
        let in_base = |id: &String| base_common.contains(id);
        let local_common: Vec<String> = local.iter().filter(|id| in_base(id)).cloned().collect();
        let confirmed_common: Vec<String> =
            confirmed.iter().filter(|id| in_base(id)).cloned().collect();
        let local_reordered = local_common != base_common;
        let confirmed_reordered = confirmed_common != base_common;
        if local_reordered && confirmed_reordered && local_common != confirmed_common {
            conflicts.push(WorkspaceConflict {
                resource: resource.to_string(),
                field: "order".to_string(),
            });
        }
        let (mut result, source) = if local_reordered && !confirmed_reordered {
            (local.clone(), confirmed)
        } else if confirmed_reordered && !local_reordered {
            (confirmed.clone(), local)
        } else if local_reordered && confirmed_reordered && local_common != confirmed_common {
            (local.clone(), confirmed)
        } else {
            // Neither reordered base items, or both produced the same base
            // order: start from confirmed and merge local-only insertions.
            (confirmed.clone(), local)
        };
        for (index, id) in source.iter().enumerate() {
            if result.contains(id) || !alive.contains(id) {
                continue;
            }
            let previous = source[..index]
                .iter()
                .rev()
                .find(|candidate| result.contains(candidate));
            if let Some(previous) = previous {
                let position = result
                    .iter()
                    .position(|candidate| candidate == previous)
                    .map(|position| position + 1)
                    .unwrap_or(result.len());
                result.insert(position, id.clone());
                continue;
            }
            let next = source[index + 1..]
                .iter()
                .find(|candidate| result.contains(candidate));
            if let Some(next) = next {
                let position = result
                    .iter()
                    .position(|candidate| candidate == next)
                    .unwrap_or(result.len());
                result.insert(position, id.clone());
            } else {
                result.push(id.clone());
            }
        }
        result
    };
    let mut result = order;
    let present: std::collections::HashSet<String> = result.iter().cloned().collect();
    for id in alive {
        if !present.contains(id) {
            result.push(id.clone());
        }
    }
    result
}

fn merge_by_id<T: Clone + PartialEq>(
    base: &[T],
    local: &[T],
    confirmed: &[T],
    id: impl Fn(&T) -> String,
    resource: &str,
    conflicts: &mut Vec<WorkspaceConflict>,
) -> Vec<T> {
    let base_map: HashMap<String, &T> = base.iter().map(|item| (id(item), item)).collect();
    let local_map: HashMap<String, &T> = local.iter().map(|item| (id(item), item)).collect();
    let confirmed_map: HashMap<String, &T> =
        confirmed.iter().map(|item| (id(item), item)).collect();
    let mut keys = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();
    for item in base.iter().chain(local.iter()).chain(confirmed.iter()) {
        let key = id(item);
        if seen_keys.insert(key.clone()) {
            keys.push(key);
        }
    }
    let mut merged = Vec::new();
    for key in &keys {
        let item = match (
            base_map.get(key),
            local_map.get(key),
            confirmed_map.get(key),
        ) {
            (Some(b), Some(l), Some(r)) => Some(merge_value(*b, *l, *r, resource, key, conflicts)),
            (Some(b), Some(l), None) => {
                if *l == *b {
                    None
                } else {
                    conflicts.push(WorkspaceConflict {
                        resource: resource.to_string(),
                        field: format!("{key}:deleted"),
                    });
                    Some((*l).clone())
                }
            }
            (Some(b), None, Some(r)) => {
                if *r == *b {
                    None
                } else {
                    conflicts.push(WorkspaceConflict {
                        resource: resource.to_string(),
                        field: format!("{key}:deleted"),
                    });
                    Some((*r).clone())
                }
            }
            (None, Some(l), Some(r)) if *l == *r => Some((*l).clone()),
            (None, Some(l), Some(_)) => {
                conflicts.push(WorkspaceConflict {
                    resource: resource.to_string(),
                    field: key.clone(),
                });
                Some((*l).clone())
            }
            (None, Some(l), None) => Some((*l).clone()),
            (None, None, Some(r)) => Some((*r).clone()),
            (Some(b), None, None) => {
                let _ = b;
                None
            }
            (None, None, None) => None,
        };
        if let Some(item) = item {
            merged.push((key.clone(), item));
        }
    }
    let alive: std::collections::HashSet<String> =
        merged.iter().map(|(key, _)| key.clone()).collect();
    let order = merge_order(
        &base.iter().map(&id).collect::<Vec<_>>(),
        &local.iter().map(&id).collect::<Vec<_>>(),
        &confirmed.iter().map(&id).collect::<Vec<_>>(),
        &alive,
        resource,
        conflicts,
    );
    let merged_map: HashMap<String, T> = merged.into_iter().collect();
    order
        .into_iter()
        .filter_map(|key| merged_map.get(&key).cloned())
        .collect()
}

fn merge_map<T: Clone + PartialEq>(
    base: &std::collections::BTreeMap<String, T>,
    local: &std::collections::BTreeMap<String, T>,
    confirmed: &std::collections::BTreeMap<String, T>,
    resource: &str,
    field: &str,
    conflicts: &mut Vec<WorkspaceConflict>,
) -> std::collections::BTreeMap<String, T> {
    let mut result = std::collections::BTreeMap::new();
    let mut keys: Vec<&String> = base
        .keys()
        .chain(local.keys())
        .chain(confirmed.keys())
        .collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        match (base.get(key), local.get(key), confirmed.get(key)) {
            (Some(b), Some(l), Some(c)) => {
                result.insert(
                    key.clone(),
                    merge_value(b, l, c, resource, &format!("{field}.{key}"), conflicts),
                );
            }
            (Some(_), Some(l), None) => {
                conflicts.push(WorkspaceConflict {
                    resource: resource.to_string(),
                    field: format!("{field}.{key}:deleted"),
                });
                result.insert(key.clone(), l.clone());
            }
            (Some(_), None, Some(c)) => {
                conflicts.push(WorkspaceConflict {
                    resource: resource.to_string(),
                    field: format!("{field}.{key}:deleted"),
                });
                result.insert(key.clone(), c.clone());
            }
            (None, Some(l), Some(c)) if l == c => {
                result.insert(key.clone(), l.clone());
            }
            (None, Some(l), Some(_)) => {
                conflicts.push(WorkspaceConflict {
                    resource: resource.to_string(),
                    field: format!("{field}.{key}"),
                });
                result.insert(key.clone(), l.clone());
            }
            (None, Some(l), None) => {
                result.insert(key.clone(), l.clone());
            }
            (None, None, Some(c)) => {
                result.insert(key.clone(), c.clone());
            }
            _ => {}
        }
    }
    result
}

fn merge_blocks(
    base: &[super::Block],
    local: &[super::Block],
    confirmed: &[super::Block],
    resource: &str,
    conflicts: &mut Vec<WorkspaceConflict>,
) -> Vec<super::Block> {
    let base_map: HashMap<&str, &super::Block> = base
        .iter()
        .map(|block| (block.id.as_str(), block))
        .collect();
    let local_map: HashMap<&str, &super::Block> = local
        .iter()
        .map(|block| (block.id.as_str(), block))
        .collect();
    let confirmed_map: HashMap<&str, &super::Block> = confirmed
        .iter()
        .map(|block| (block.id.as_str(), block))
        .collect();
    let mut keys: Vec<String> = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();
    for block in base.iter().chain(local.iter()).chain(confirmed.iter()) {
        if seen_keys.insert(block.id.clone()) {
            keys.push(block.id.clone());
        }
    }
    let mut merged_map: HashMap<String, super::Block> = HashMap::new();
    for key in &keys {
        let block_key = key.as_str();
        let merged = match (
            base_map.get(block_key),
            local_map.get(block_key),
            confirmed_map.get(block_key),
        ) {
            (Some(b), Some(l), Some(c)) => {
                if *l == *b {
                    Some((*c).clone())
                } else if *c == *b || l == c {
                    Some((*l).clone())
                } else {
                    conflicts.push(WorkspaceConflict {
                        resource: resource.to_string(),
                        field: format!("block.{block_key}"),
                    });
                    Some((*l).clone())
                }
            }
            (Some(b), Some(l), None) => {
                if *l == *b {
                    None
                } else {
                    conflicts.push(WorkspaceConflict {
                        resource: resource.to_string(),
                        field: format!("block.{block_key}:deleted"),
                    });
                    Some((*l).clone())
                }
            }
            (Some(b), None, Some(c)) => {
                if *c == *b {
                    None
                } else {
                    conflicts.push(WorkspaceConflict {
                        resource: resource.to_string(),
                        field: format!("block.{block_key}:deleted"),
                    });
                    Some((*c).clone())
                }
            }
            (None, Some(l), Some(c)) if l == c => Some((*l).clone()),
            (None, Some(l), Some(_)) => {
                conflicts.push(WorkspaceConflict {
                    resource: resource.to_string(),
                    field: format!("block.{block_key}"),
                });
                Some((*l).clone())
            }
            (None, Some(l), None) => Some((*l).clone()),
            (None, None, Some(c)) => Some((*c).clone()),
            _ => None,
        };
        if let Some(block) = merged {
            merged_map.insert(key.clone(), block);
        }
    }
    let alive: std::collections::HashSet<String> = merged_map.keys().cloned().collect();
    let order = merge_order(
        &base
            .iter()
            .map(|block| block.id.clone())
            .collect::<Vec<_>>(),
        &local
            .iter()
            .map(|block| block.id.clone())
            .collect::<Vec<_>>(),
        &confirmed
            .iter()
            .map(|block| block.id.clone())
            .collect::<Vec<_>>(),
        &alive,
        resource,
        conflicts,
    );
    order
        .into_iter()
        .filter_map(|id| merged_map.get(&id).cloned())
        .collect()
}

fn merge_page(
    base: &Page,
    local: &Page,
    confirmed: &Page,
    conflicts: &mut Vec<WorkspaceConflict>,
) -> Page {
    if local == base {
        return confirmed.clone();
    }
    if confirmed == base || local == confirmed {
        return local.clone();
    }
    let resource = format!("page.{}", base.id);
    let mut merged = base.clone();
    macro_rules! merge_field {
        ($field:ident) => {
            merged.$field = merge_value(
                &base.$field,
                &local.$field,
                &confirmed.$field,
                &resource,
                stringify!($field),
                conflicts,
            );
        };
    }
    merge_field!(title);
    merge_field!(icon);
    merge_field!(parent);
    merge_field!(favorite);
    merge_field!(locked);
    merge_field!(available_offline);
    merge_field!(show_toc);
    merge_field!(appearance);
    merge_field!(discussions);
    merge_field!(inline_comments);
    merge_field!(archived);
    merge_field!(trashed);
    merge_field!(cover);
    merge_field!(cover_design);
    merge_field!(cover_focus);
    merge_field!(data_source_id);
    merge_field!(created_by);
    merge_field!(updated_at);
    merged.comments = merge_by_id(
        &base.comments,
        &local.comments,
        &confirmed.comments,
        |comment| comment.id.clone(),
        &resource,
        conflicts,
    );
    merged.blocks = merge_blocks(
        &base.blocks,
        &local.blocks,
        &confirmed.blocks,
        &resource,
        conflicts,
    );
    merged.rows = merge_by_id(
        &base.rows,
        &local.rows,
        &confirmed.rows,
        |row| row.id.clone(),
        &resource,
        conflicts,
    );
    merged.properties = merge_map(
        &base.properties,
        &local.properties,
        &confirmed.properties,
        &resource,
        "properties",
        conflicts,
    );
    // The edit token belongs to the confirmed server base; local draft edits
    // are reapplied on top of that token (spec 0779).
    merged.edit_revision = confirmed.edit_revision;
    merged
}

fn merge_page_list(
    base: &[Page],
    local: &[Page],
    confirmed: &[Page],
    conflicts: &mut Vec<WorkspaceConflict>,
) -> Vec<Page> {
    let base_map: HashMap<&str, &Page> = base.iter().map(|page| (page.id.as_str(), page)).collect();
    let local_map: HashMap<&str, &Page> =
        local.iter().map(|page| (page.id.as_str(), page)).collect();
    let confirmed_map: HashMap<&str, &Page> = confirmed
        .iter()
        .map(|page| (page.id.as_str(), page))
        .collect();
    let mut keys: Vec<String> = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();
    for page in base.iter().chain(local.iter()).chain(confirmed.iter()) {
        if seen_keys.insert(page.id.clone()) {
            keys.push(page.id.clone());
        }
    }
    let mut merged_map: HashMap<String, Page> = HashMap::new();
    for key in &keys {
        let page_key = key.as_str();
        let page = match (
            base_map.get(page_key),
            local_map.get(page_key),
            confirmed_map.get(page_key),
        ) {
            (Some(b), Some(l), Some(c)) => Some(merge_page(b, l, c, conflicts)),
            (Some(b), Some(l), None) => {
                if *l == *b {
                    None
                } else {
                    conflicts.push(WorkspaceConflict {
                        resource: format!("page.{page_key}"),
                        field: "deleted".to_string(),
                    });
                    Some((*l).clone())
                }
            }
            (Some(b), None, Some(c)) => {
                if *c == *b {
                    None
                } else {
                    conflicts.push(WorkspaceConflict {
                        resource: format!("page.{page_key}"),
                        field: "deleted".to_string(),
                    });
                    Some((*c).clone())
                }
            }
            (None, Some(l), Some(c)) if l == c => Some((*l).clone()),
            (None, Some(l), Some(_)) => {
                conflicts.push(WorkspaceConflict {
                    resource: format!("page.{page_key}"),
                    field: "created".to_string(),
                });
                Some((*l).clone())
            }
            (None, Some(l), None) => Some((*l).clone()),
            (None, None, Some(c)) => Some((*c).clone()),
            _ => None,
        };
        if let Some(page) = page {
            merged_map.insert(key.clone(), page);
        }
    }
    let alive: std::collections::HashSet<String> = merged_map.keys().cloned().collect();
    let order = merge_order(
        &base.iter().map(|page| page.id.clone()).collect::<Vec<_>>(),
        &local.iter().map(|page| page.id.clone()).collect::<Vec<_>>(),
        &confirmed
            .iter()
            .map(|page| page.id.clone())
            .collect::<Vec<_>>(),
        &alive,
        "workspace.pages",
        conflicts,
    );
    order
        .into_iter()
        .filter_map(|id| merged_map.get(&id).cloned())
        .collect()
}

/// Reconcile one authoritative server confirmation with local pending edits
/// using three-way merge rules and report any true same-field conflicts.
pub fn reconcile_workspace_confirmation_result(
    base: &Workspace,
    local: &Workspace,
    confirmed: &Workspace,
) -> ReconciliationResult {
    let mut conflicts = Vec::new();
    let mut result = confirmed.clone();
    result.replace_pages(merge_page_list(
        &base.pages,
        &local.pages,
        &confirmed.pages,
        &mut conflicts,
    ));
    result.name = merge_value(
        &base.name,
        &local.name,
        &confirmed.name,
        "workspace",
        "name",
        &mut conflicts,
    );
    result.settings = merge_value(
        &base.settings,
        &local.settings,
        &confirmed.settings,
        "workspace",
        "settings",
        &mut conflicts,
    );
    result.comments = merge_by_id(
        &base.comments,
        &local.comments,
        &confirmed.comments,
        |comment| comment.id.clone(),
        "workspace.comments",
        &mut conflicts,
    );
    result.databases = merge_by_id(
        &base.databases,
        &local.databases,
        &confirmed.databases,
        |database| database.id.clone(),
        "workspace.databases",
        &mut conflicts,
    );
    result.data_sources = merge_by_id(
        &base.data_sources,
        &local.data_sources,
        &confirmed.data_sources,
        |source| source.id.clone(),
        "workspace.data_sources",
        &mut conflicts,
    );
    result.views = merge_by_id(
        &base.views,
        &local.views,
        &confirmed.views,
        |view| view.id.clone(),
        "workspace.views",
        &mut conflicts,
    );
    result.file_uploads = merge_by_id(
        &base.file_uploads,
        &local.file_uploads,
        &confirmed.file_uploads,
        |upload| upload.id.clone(),
        "workspace.file_uploads",
        &mut conflicts,
    );
    result.assets = merge_by_id(
        &base.assets,
        &local.assets,
        &confirmed.assets,
        |asset| asset.id.clone(),
        "workspace.assets",
        &mut conflicts,
    );
    result.version = confirmed.version;
    result.revision_digest = confirmed.revision_digest.clone();
    if conflicts.is_empty() {
        ReconciliationResult::Merged(result)
    } else {
        ReconciliationResult::Conflict {
            draft: result,
            conflicts,
        }
    }
}

/// Reconcile one authoritative server confirmation with local pending edits.
///
/// Three-way merging preserves independent local and remote changes on the
/// same page/entity. True same-field conflicts keep the local draft and are
/// reported by [`reconcile_workspace_confirmation_result`] (spec 0777).
pub fn reconcile_workspace_confirmation(
    base: &Workspace,
    local: &Workspace,
    confirmed: &Workspace,
) -> Workspace {
    ConfirmationController::new()
        .confirm(base, local, confirmed)
        .workspace
}

/// Apply an explicit conflict resolution (`KeepLocal` or `KeepRemote`) to only
/// the conflicted fields/blocks/order/entities, preserving independent local
/// edits, then verify the resolution postcondition and workspace integrity
/// (spec 0826). `SaveAsCopy` resolves the conflicted fields from `remote` after
/// the caller preserves local copies.
pub fn apply_workspace_conflict_resolution(
    draft: &mut Workspace,
    local: &Workspace,
    remote: &Workspace,
    conflicts: &[WorkspaceConflict],
    resolution: ConflictResolution,
) -> bool {
    if conflicts.is_empty() {
        return false;
    }
    let source = match resolution {
        ConflictResolution::KeepLocal => local,
        ConflictResolution::KeepRemote | ConflictResolution::SaveAsCopy => remote,
    };
    for conflict in conflicts {
        if !apply_conflict_source(draft, source, conflict) {
            return false;
        }
    }
    if !conflicts
        .iter()
        .all(|conflict| conflict_matches_source(draft, source, conflict))
    {
        return false;
    }
    super::WorkspaceIntegrity::validate(draft).is_ok()
}

fn fields_entity_id(field: &str) -> &str {
    field.strip_suffix(":deleted").unwrap_or(field)
}

fn sync_entity<T: Clone + PartialEq>(
    target: &mut Vec<T>,
    source: &[T],
    key: &str,
    id: impl Fn(&T) -> &str,
) {
    let existing = target.iter().position(|item| id(item) == key);
    if let Some(source_item) = source.iter().find(|item| id(item) == key) {
        if let Some(index) = existing {
            target[index] = source_item.clone();
        } else {
            target.push(source_item.clone());
        }
    } else if let Some(index) = existing {
        target.remove(index);
    }
}

fn entity_matches<T: Clone + PartialEq>(
    target: &[T],
    source: &[T],
    key: &str,
    id: impl Fn(&T) -> &str,
) -> bool {
    let target_item = target.iter().find(|item| id(item) == key);
    let source_item = source.iter().find(|item| id(item) == key);
    target_item == source_item
}

fn find_block<'a>(blocks: &'a [super::Block], id: &str) -> Option<&'a super::Block> {
    for block in blocks {
        if block.id == id {
            return Some(block);
        }
        if let Some(found) = find_block(&block.children, id) {
            return Some(found);
        }
    }
    None
}

fn replace_block(blocks: &mut [super::Block], replacement: &super::Block) -> bool {
    for block in blocks {
        if block.id == replacement.id {
            *block = replacement.clone();
            return true;
        }
        if replace_block(&mut block.children, replacement) {
            return true;
        }
    }
    false
}

fn remove_block(blocks: &mut Vec<super::Block>, id: &str) -> bool {
    if let Some(index) = blocks.iter().position(|block| block.id == id) {
        blocks.remove(index);
        return true;
    }
    for block in blocks {
        if remove_block(&mut block.children, id) {
            return true;
        }
    }
    false
}

fn insert_block(target: &mut Vec<super::Block>, source: &[super::Block], block_id: &str) -> bool {
    if let Some(source_block) = find_block(source, block_id) {
        if replace_block(target, source_block) {
            return true;
        }
        // Insert into the matching source container preserving sibling order.
        if let Some(index) = source.iter().position(|block| block.id == block_id) {
            let position = index.min(target.len());
            target.insert(position, source_block.clone());
            return true;
        }
        for parent in source {
            if let Some(target_parent) = find_block_mut(target, &parent.id)
                && insert_block(&mut target_parent.children, &parent.children, block_id)
            {
                return true;
            }
        }
        target.push(source_block.clone());
        return true;
    }
    false
}

fn find_block_mut<'a>(blocks: &'a mut [super::Block], id: &str) -> Option<&'a mut super::Block> {
    for block in blocks {
        if block.id == id {
            return Some(block);
        }
        if let Some(found) = find_block_mut(&mut block.children, id) {
            return Some(found);
        }
    }
    None
}

fn apply_block_conflict(
    draft_page: &mut super::Page,
    source_page: &super::Page,
    block_id: &str,
) -> bool {
    let source_block = find_block(&source_page.blocks, block_id).cloned();
    let target_block = find_block(&draft_page.blocks, block_id).cloned();
    match (source_block, target_block) {
        (Some(source_block), Some(target_block)) => {
            if target_block == source_block {
                true
            } else {
                replace_block(&mut draft_page.blocks, &source_block)
            }
        }
        (Some(_), None) => insert_block(&mut draft_page.blocks, &source_page.blocks, block_id),
        (None, Some(_)) => remove_block(&mut draft_page.blocks, block_id),
        (None, None) => true,
    }
}

fn block_conflict_matches(page: &super::Page, source: &super::Page, block_id: &str) -> bool {
    find_block(&page.blocks, block_id) == find_block(&source.blocks, block_id)
}

fn apply_page_field(target: &mut super::Page, source: &super::Page, field: &str) -> bool {
    match field {
        "title" => target.title = source.title.clone(),
        "icon" => target.icon = source.icon.clone(),
        "favorite" => target.favorite = source.favorite,
        "locked" => target.locked = source.locked,
        "available_offline" => target.available_offline = source.available_offline,
        "show_toc" => target.show_toc = source.show_toc,
        "appearance" => target.appearance = source.appearance,
        "discussions" => target.discussions = source.discussions,
        "inline_comments" => target.inline_comments = source.inline_comments,
        "archived" => target.archived = source.archived,
        "trashed" => target.trashed = source.trashed,
        "cover" => target.cover = source.cover.clone(),
        "cover_design" => target.cover_design = source.cover_design.clone(),
        "cover_focus" => target.cover_focus = source.cover_focus,
        "data_source_id" => target.data_source_id = source.data_source_id.clone(),
        "created_by" => target.created_by = source.created_by.clone(),
        "updated_at" => target.updated_at = source.updated_at.clone(),
        _ => return false,
    }
    true
}

fn page_field_matches(page: &super::Page, source: &super::Page, field: &str) -> bool {
    match field {
        "title" => page.title == source.title,
        "icon" => page.icon == source.icon,
        "favorite" => page.favorite == source.favorite,
        "locked" => page.locked == source.locked,
        "available_offline" => page.available_offline == source.available_offline,
        "show_toc" => page.show_toc == source.show_toc,
        "appearance" => page.appearance == source.appearance,
        "discussions" => page.discussions == source.discussions,
        "inline_comments" => page.inline_comments == source.inline_comments,
        "archived" => page.archived == source.archived,
        "trashed" => page.trashed == source.trashed,
        "cover" => page.cover == source.cover,
        "cover_design" => page.cover_design == source.cover_design,
        "cover_focus" => page.cover_focus == source.cover_focus,
        "data_source_id" => page.data_source_id == source.data_source_id,
        "created_by" => page.created_by == source.created_by,
        "updated_at" => page.updated_at == source.updated_at,
        "parent" => page.parent == source.parent,
        _ => false,
    }
}

fn apply_conflict_source(
    draft: &mut Workspace,
    source: &Workspace,
    conflict: &WorkspaceConflict,
) -> bool {
    if conflict.resource == "workspace" {
        return match conflict.field.as_str() {
            "name" => {
                draft.name = source.name.clone();
                true
            }
            "settings" => {
                draft.settings = source.settings.clone();
                true
            }
            _ => false,
        };
    }
    if conflict.resource == "workspace.pages" && conflict.field == "order" {
        let mut remaining: HashMap<String, super::Page> = draft
            .pages
            .iter()
            .cloned()
            .map(|page| (page.id.clone(), page))
            .collect();
        let mut ordered = Vec::with_capacity(draft.pages.len());
        for page in &source.pages {
            if let Some(current) = remaining.remove(&page.id) {
                ordered.push(current);
            }
        }
        for page in &draft.pages {
            if let Some(current) = remaining.remove(&page.id) {
                ordered.push(current);
            }
        }
        draft.replace_pages(ordered);
        return true;
    }
    if let Some(id) = conflict.resource.strip_prefix("page.") {
        if conflict.field == "deleted" || conflict.field == "created" {
            if let Some(source_page) = source.page(id) {
                if let Some(slot) = draft.page_mut(id) {
                    *slot = source_page.clone();
                } else {
                    return draft.add_page(source_page.clone()).is_ok();
                }
            } else if draft.page(id).is_some() {
                return draft.remove_page(id).is_ok();
            }
            return true;
        }
        let Some(source_page) = source.page(id).cloned() else {
            return false;
        };
        if draft.page(id).is_none() {
            return draft.add_page(source_page).is_ok();
        }
        if conflict.field == "parent" {
            let parent = source_page.parent.clone();
            return draft.move_page(id, parent.as_deref());
        }
        let Some(draft_page) = draft.page_mut(id) else {
            return false;
        };
        if apply_page_field(draft_page, &source_page, &conflict.field) {
            return true;
        }
        if let Some(block_id) = conflict.field.strip_prefix("block.") {
            let block_id = fields_entity_id(block_id);
            return apply_block_conflict(draft_page, &source_page, block_id);
        }
        let key = fields_entity_id(&conflict.field);
        if source_page.comments.iter().any(|item| item.id == key)
            || draft_page.comments.iter().any(|item| item.id == key)
        {
            sync_entity(
                &mut draft_page.comments,
                &source_page.comments,
                key,
                |item| item.id.as_str(),
            );
            return true;
        }
        if source_page.rows.iter().any(|item| item.id == key)
            || draft_page.rows.iter().any(|item| item.id == key)
        {
            sync_entity(&mut draft_page.rows, &source_page.rows, key, |item| {
                item.id.as_str()
            });
            return true;
        }
        if let Some(property) = conflict.field.strip_prefix("properties.") {
            let value = source_page.properties.get(property).cloned();
            match value {
                Some(value) => {
                    draft_page.properties.insert(property.to_string(), value);
                }
                None => {
                    draft_page.properties.remove(property);
                }
            }
            return true;
        }
        return false;
    }
    let key = fields_entity_id(&conflict.field);
    match conflict.resource.as_str() {
        "workspace.comments" => {
            sync_entity(&mut draft.comments, &source.comments, key, |item| {
                item.id.as_str()
            });
            true
        }
        "workspace.databases" => {
            sync_entity(&mut draft.databases, &source.databases, key, |item| {
                item.id.as_str()
            });
            true
        }
        "workspace.data_sources" => {
            sync_entity(&mut draft.data_sources, &source.data_sources, key, |item| {
                item.id.as_str()
            });
            true
        }
        "workspace.views" => {
            sync_entity(&mut draft.views, &source.views, key, |item| {
                item.id.as_str()
            });
            true
        }
        "workspace.file_uploads" => {
            sync_entity(&mut draft.file_uploads, &source.file_uploads, key, |item| {
                item.id.as_str()
            });
            true
        }
        "workspace.assets" => {
            sync_entity(&mut draft.assets, &source.assets, key, |item| {
                item.id.as_str()
            });
            true
        }
        _ => false,
    }
}

fn conflict_matches_source(
    draft: &Workspace,
    source: &Workspace,
    conflict: &WorkspaceConflict,
) -> bool {
    if conflict.resource == "workspace" {
        return match conflict.field.as_str() {
            "name" => draft.name == source.name,
            "settings" => draft.settings == source.settings,
            _ => false,
        };
    }
    if conflict.resource == "workspace.pages" && conflict.field == "order" {
        let source_order: Vec<&str> = source.pages.iter().map(|page| page.id.as_str()).collect();
        let draft_order: Vec<&str> = draft
            .pages
            .iter()
            .map(|page| page.id.as_str())
            .filter(|id| source_order.contains(id))
            .collect();
        return draft_order == source_order;
    }
    if let Some(id) = conflict.resource.strip_prefix("page.") {
        if conflict.field == "deleted" || conflict.field == "created" {
            return draft.page(id).is_some() == source.page(id).is_some();
        }
        let Some(page) = draft.page(id) else {
            return false;
        };
        let Some(source_page) = source.page(id) else {
            return false;
        };
        if conflict.field.starts_with("block.") {
            return block_conflict_matches(
                page,
                source_page,
                fields_entity_id(&conflict.field["block.".len()..]),
            );
        }
        let key = fields_entity_id(&conflict.field);
        if source_page.comments.iter().any(|item| item.id == key)
            || page.comments.iter().any(|item| item.id == key)
        {
            return entity_matches(&page.comments, &source_page.comments, key, |item| {
                item.id.as_str()
            });
        }
        if source_page.rows.iter().any(|item| item.id == key)
            || page.rows.iter().any(|item| item.id == key)
        {
            return entity_matches(&page.rows, &source_page.rows, key, |item| item.id.as_str());
        }
        if let Some(property) = conflict.field.strip_prefix("properties.") {
            return page.properties.get(property) == source_page.properties.get(property);
        }
        return page_field_matches(page, source_page, &conflict.field);
    }
    let key = fields_entity_id(&conflict.field);
    match conflict.resource.as_str() {
        "workspace.comments" => entity_matches(&draft.comments, &source.comments, key, |item| {
            item.id.as_str()
        }),
        "workspace.databases" => entity_matches(&draft.databases, &source.databases, key, |item| {
            item.id.as_str()
        }),
        "workspace.data_sources" => {
            entity_matches(&draft.data_sources, &source.data_sources, key, |item| {
                item.id.as_str()
            })
        }
        "workspace.views" => {
            entity_matches(&draft.views, &source.views, key, |item| item.id.as_str())
        }
        "workspace.file_uploads" => {
            entity_matches(&draft.file_uploads, &source.file_uploads, key, |item| {
                item.id.as_str()
            })
        }
        "workspace.assets" => {
            entity_matches(&draft.assets, &source.assets, key, |item| item.id.as_str())
        }
        _ => false,
    }
}
