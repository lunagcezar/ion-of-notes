//! Incremental encrypted page catalog contract (spec 0660).

use serde::{Deserialize, Serialize};

use crate::collab::Member;
use crate::e2ee::sharing::MlsPackage;
use crate::model::{DeviceRecord, EncryptedE2eePage, MlsSharedPage};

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

/// Consistent full encrypted catalog read paired with the exact cursor
/// representing the same server state (spec 0683).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedCatalogSnapshot {
    pub cursor: u64,
    pub pages: Vec<EncryptedE2eePage>,
    pub shared_pages: Vec<MlsSharedPage>,
    pub members: Vec<Member>,
    pub devices: Vec<DeviceRecord>,
    pub mls_packages: Vec<MlsPackage>,
}
