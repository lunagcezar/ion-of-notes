//! Incremental encrypted page catalog contract (spec 0660).

use serde::{Deserialize, Serialize};

use crate::model::{EncryptedE2eePage, MlsSharedPage};

/// One bounded entry in the encrypted catalog change log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedCatalogChange {
    pub seq: u64,
    pub pages: Vec<String>,
    pub directory_changed: bool,
}

/// Delta response for incremental encrypted page synchronization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedCatalogDelta {
    pub cursor: u64,
    /// True when the caller must perform a full catalog refresh.
    pub reset_required: bool,
    pub changed_pages: Vec<EncryptedE2eePage>,
    pub mls_pages: Vec<MlsSharedPage>,
    pub removed_pages: Vec<String>,
}
