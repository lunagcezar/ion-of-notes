//! Pure workspace data model. No I/O, no UI types.
//!
//! `Workspace` owns an ordered set of `Page`s. Pages form a tree through
//! `parent`, hold editable `Block`s, and may carry inline `TableRow`s for a
//! simple database view.
//!
//! This root file is a facade: one module per domain group, re-exported here so
//! `crate::*` and the integration tests keep one stable surface.

use jiff::{Timestamp, tz::Offset};

mod block;
mod catalog;
mod comment;
mod crypto;
mod database;
mod database_ops;
mod decimal;
mod diff;
mod dto;
mod e2ee;
mod file;
mod formula;
mod image_asset;
mod index;
mod page;
mod property;
mod rich_text;
mod rollup;
mod search;
mod seed;
mod settings;
mod text_edit;
mod user;
mod view;
mod workspace;

pub use block::{Block, BlockColors, BlockKind, BlockReaction};
pub use block::{walk_blocks, walk_blocks_mut};
pub use catalog::{WorkspaceCatalog, WorkspaceSummary};
pub use comment::{Comment, CommentDisplayName};
pub use crypto::{
    CryptoError, DEFAULT_KDF_ITERATIONS, DEFAULT_KDF_MEMORY_KIB, DEFAULT_KDF_PARALLELISM,
    ENVELOPE_VERSION, EncryptedEnvelope, EncryptedVault, EncryptedVaultInput, KdfParams,
    decrypt_page, decrypt_workspace, encrypt_page, encrypt_workspace, workspace_associated_data,
};
pub use database::{
    DataSource, DataSourceInput, DataSourceRef, Database, DatabaseInput, PagePropertiesInput,
    TableRow,
};
pub use decimal::Decimal;
pub use diff::{PageDiff, WorkspaceChanges};
pub use dto::{
    AttachmentInput, BlockChildrenRequest, BlockDto, BlockInput, CommentAnchor,
    CommentDisplayNameDto, CommentDto, CommentInput, CommentRange, CommentReactionToggle,
    CommentStateInput, ParentDto,
};
pub use e2ee::{
    ATTACHMENT_CHUNK_BYTES, AttachmentMetadata, DeviceConfirmation, DeviceEnrollmentInput,
    DeviceIdentity, DeviceRecord, DeviceRevocationImpact, DeviceRevocationInput,
    DeviceVerificationChallenge, DeviceVerificationComplete, DeviceVerificationConfirmInput,
    DeviceVerificationCreateInput, E2eeModeInput, EncryptedAttachment, EncryptedAttachmentInput,
    EncryptedAttachmentRecord, EncryptedBlob, EncryptedE2eePage, EncryptedE2eePageInput,
    EncryptedRecoveryInput, EncryptedRecoveryRecord, EncryptedSyncPage, EncryptedSyncUpdate,
    HpkeEnvelope, MlsDevice, MlsGroupLifecycle, MlsGroupWelcome, MlsProcessed, SyncHead,
    check_sync_head, create_sync_update, decrypt_attachment, decrypt_page_content,
    decrypt_recovery_bundle, decrypt_workspace_pages, derive_attachment_key, derive_page_key,
    detect_equivocation, device_approval_payload, device_binding_payload, device_content_key_aad,
    device_revocation_payload, device_verification_ack_payload, device_verification_code_aad,
    device_verification_confirm_payload, device_verification_create_payload, encrypt_attachment,
    encrypt_page_content, encrypt_recovery_bundle, generate_content_key,
    generate_device_verification_code, generate_recovery_key, hpke_open, hpke_seal,
    local_ai_allowed, open_device_verification_code, open_with_content_key,
    page_content_associated_data, recovery_record, seal_device_verification_code,
    seal_with_content_key, search_e2ee_pages, server_ai_allowed, verify_device_approval,
    verify_device_revocation, verify_device_self_enrollment, verify_device_verification_ack,
    verify_device_verification_confirm, verify_device_verification_create, verify_sync_chain,
    verify_sync_update,
};
pub use e2ee::{validate_mls_commit, validate_mls_key_package, validate_mls_welcome};
pub use file::{CommentAttachment, FileObject, FileUpload, FileUploadInput, UploadStatus};
pub use formula::{
    FormulaError, evaluate as evaluate_formula, evaluate_property as evaluate_formula_property,
};
pub use image_asset::{ImageAsset, ImageAssetKind, ImageBlock, ImageCrop};
pub use page::{
    CoverDesign, CoverGradient, Page, PageAppearance, PageDraft, PageFont, PageSummary,
    SearchResult, WorkspaceError,
};
pub use property::{
    DateValue, FileRef, FormulaResult, OptionRef, PageProperty, PageRef, Property, PropertyConfig,
    PropertyType, PropertyValue, RollupResult, SelectOption, StatusGroup,
};
pub use rich_text::{Annotations, Equation, Mention, RichText, TextContent, TextLink};
pub use rollup::rollup_result_text;
pub use settings::{
    CustomTemplate, NumberFormat, ShortcutOpen, SidebarLayout, SidebarPreset, SidebarSection,
    SidebarSectionSource, SidebarShortcut, SidebarTab, TimeFormat, WorkspaceContentMode,
    WorkspaceGroup, WorkspaceSettings, normalize_email_domain,
};
pub use text_edit::{
    TextEdit, rebase_comment_anchor, rebase_comments_between_pages, rebase_comments_for_block,
};
pub use user::{Bot, BotOwner, Person, ProfileAvatar, UserDto, UserRef, UserType, WorkspaceLimits};
pub use view::{
    Filter, Sort, SortDirection, View, ViewConfig, ViewGroup, ViewInput, ViewQueryInput,
    ViewQueryResult, ViewType,
};
pub use workspace::Workspace;

/// A short, human-friendly timestamp used for display only.
pub fn now_label() -> String {
    Timestamp::now().strftime("%b %d, %Y %H:%M").to_string()
}

/// An ISO-8601 timestamp for the v2 API.
pub fn now_iso() -> String {
    format_timestamp_rfc3339(Timestamp::now())
}

/// Preserve the UTC offset and fractional precision used by existing records.
pub fn format_timestamp_rfc3339(timestamp: Timestamp) -> String {
    let nanos = timestamp.subsec_nanosecond();
    let precision = if nanos == 0 {
        0
    } else if nanos % 1_000_000 == 0 {
        3
    } else if nanos % 1_000 == 0 {
        6
    } else {
        9
    };
    format!(
        "{:.*}",
        precision,
        timestamp.display_with_offset(Offset::UTC)
    )
}
