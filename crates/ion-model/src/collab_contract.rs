//! Shared collaboration value types used by client and server contracts.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::page_snapshot::PageSnapshot;

/// Access level granted by a share. Mirrors the "Full access" / "Can edit" /
/// "Can view" / "No access" choices in the Share popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    Full,
    Edit,
    View,
    None,
}

impl Access {
    pub fn label(&self) -> &'static str {
        match self {
            Access::Full => "Full access",
            Access::Edit => "Can edit",
            Access::View => "Can view",
            Access::None => "No access",
        }
    }

    pub fn can_write(&self) -> bool {
        matches!(self, Access::Full | Access::Edit)
    }
}

/// A stored version snapshot of a page (server-side version history).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageVersion {
    pub version: u64,
    pub page_id: String,
    pub title: String,
    pub actor: String,
    pub updated_at: String,
    pub snapshot: Arc<PageSnapshot>,
}
