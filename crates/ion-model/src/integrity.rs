//! Shared semantic integrity validation for workspace entities.
//!
//! This validator owns the entity-level invariants reused by workspace
//! replacement, import, persistence checks and backup/restore verification
//! (spec 0823). Storage-specific checks such as upload body presence remain in
//! the operations layer.

use std::collections::{HashMap, HashSet};
use std::fmt;

use super::{Block, Workspace};

/// A violated workspace entity invariant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceIntegrityError {
    EmptyPageId,
    DuplicatePageId(String),
    InvalidParent { page: String, parent: String },
    ParentCycle(String),
    ActivePageUnderTrashedParent { page: String, parent: String },
    MissingMarkerTarget { page: String, target: String },
}

impl fmt::Display for WorkspaceIntegrityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPageId => write!(formatter, "workspace contains an empty page ID"),
            Self::DuplicatePageId(id) => {
                write!(formatter, "workspace contains duplicate page ID {id}")
            }
            Self::InvalidParent { page, parent } => {
                write!(formatter, "page {page} references missing parent {parent}")
            }
            Self::ParentCycle(page) => {
                write!(formatter, "page {page} participates in a parent cycle")
            }
            Self::ActivePageUnderTrashedParent { page, parent } => {
                write!(
                    formatter,
                    "active page {page} has a trashed parent {parent}"
                )
            }
            Self::MissingMarkerTarget { page, target } => write!(
                formatter,
                "page {page} has a ChildPage marker pointing to missing page {target}"
            ),
        }
    }
}

impl std::error::Error for WorkspaceIntegrityError {}

/// Entity-level semantic validation shared across mutation and recovery paths.
pub struct WorkspaceIntegrity;

impl WorkspaceIntegrity {
    /// Validate one proposed page mutation against the current workspace
    /// without cloning the complete snapshot (R33 mutation admission).
    pub fn validate_page_candidate(
        workspace: &Workspace,
        candidate: &super::Page,
    ) -> Result<(), WorkspaceIntegrityError> {
        if candidate.id.is_empty() {
            return Err(WorkspaceIntegrityError::EmptyPageId);
        }
        let mut by_id: HashMap<&str, &super::Page> = workspace
            .pages
            .iter()
            .filter(|page| page.id != candidate.id)
            .map(|page| (page.id.as_str(), page))
            .collect();
        if by_id.insert(candidate.id.as_str(), candidate).is_some() {
            return Err(WorkspaceIntegrityError::DuplicatePageId(
                candidate.id.clone(),
            ));
        }
        validate_page_hierarchy(candidate, &by_id)?;
        validate_markers(&candidate.id, &candidate.blocks, &by_id)
    }

    /// Validate page identity, parent references, cycles, trash coherence and
    /// subpage markers for a complete workspace snapshot.
    pub fn validate(workspace: &Workspace) -> Result<(), WorkspaceIntegrityError> {
        let mut by_id: HashMap<&str, &super::Page> = HashMap::with_capacity(workspace.pages.len());
        for page in &workspace.pages {
            if page.id.is_empty() {
                return Err(WorkspaceIntegrityError::EmptyPageId);
            }
            if by_id.insert(page.id.as_str(), page).is_some() {
                return Err(WorkspaceIntegrityError::DuplicatePageId(page.id.clone()));
            }
        }
        for page in &workspace.pages {
            validate_page_hierarchy(page, &by_id)?;
            validate_markers(&page.id, &page.blocks, &by_id)?;
        }
        Ok(())
    }
}

fn validate_page_hierarchy(
    page: &super::Page,
    by_id: &HashMap<&str, &super::Page>,
) -> Result<(), WorkspaceIntegrityError> {
    if let Some(parent_id) = page.parent.as_deref() {
        let Some(parent) = by_id.get(parent_id) else {
            return Err(WorkspaceIntegrityError::InvalidParent {
                page: page.id.clone(),
                parent: parent_id.to_string(),
            });
        };
        if !page.trashed && parent.trashed {
            return Err(WorkspaceIntegrityError::ActivePageUnderTrashedParent {
                page: page.id.clone(),
                parent: parent_id.to_string(),
            });
        }
        let mut seen: HashSet<&str> = HashSet::new();
        seen.insert(page.id.as_str());
        let mut cursor = Some(parent_id);
        while let Some(current) = cursor {
            if !seen.insert(current) {
                return Err(WorkspaceIntegrityError::ParentCycle(page.id.clone()));
            }
            let Some(parent_page) = by_id.get(current) else {
                return Err(WorkspaceIntegrityError::InvalidParent {
                    page: page.id.clone(),
                    parent: current.to_string(),
                });
            };
            cursor = parent_page.parent.as_deref();
        }
    }
    Ok(())
}

fn validate_markers(
    page_id: &str,
    blocks: &[Block],
    pages: &HashMap<&str, &super::Page>,
) -> Result<(), WorkspaceIntegrityError> {
    for block in blocks {
        if block.kind.is_child_page() && !pages.contains_key(block.text.as_str()) {
            return Err(WorkspaceIntegrityError::MissingMarkerTarget {
                page: page_id.to_string(),
                target: block.text.clone(),
            });
        }
        validate_markers(page_id, &block.children, pages)?;
    }
    Ok(())
}
