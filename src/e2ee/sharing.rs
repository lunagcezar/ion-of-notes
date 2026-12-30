//! MLS delivery and permission contract. All content and MLS wire payloads are opaque.

mod delivery;
mod session;

pub use session::{
    MlsSaveConflict, PermissionChange, SessionResult, SharedPageDraft, SharingCatalog,
    SharingSession,
};

pub use crate::model::{
    EncryptedPageState, MlsAction, MlsChange, MlsGroupState, MlsMutationResult, MlsPackage,
    MlsRequest, MlsSaveReceipt, MlsSharedPage, MlsTransition, SharedPageIssue,
};
