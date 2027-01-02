//! Collaboration domain: accounts, membership, sharing, synchronization and
//! the workspace export tree.
//!
//! This is the **domain + application seam** for the self-hosted
//! client/server architecture. It contains no egui, eframe, socket or file
//! types (the domain must not know the infrastructure or the GUI). Everything
//! here is a small, serde-friendly data shape or a pure function, in keeping
//! with DRY, SOLID and the pragmatic Clean Architecture rules in `AGENTS.md`.
//!
//! The `WorkspaceApi` transport in `server.rs` exposes these shapes over the
//! decided REST + WebSocket contract (see `docs/adr-003-*`). The JSON/CSV
//! export mirrors a real workspace export: a page tree of markdown files,
//! "folder" markdown files that link to their sub-pages, and a `People` folder
//! that records workspace membership and access.

use crate::webhooks::{WebhookDelivery, WebhookEvent, WebhookSubscription};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Keep at most this many snapshots per page (newest first).
pub const MAX_VERSIONS_PER_PAGE: usize = 50;

/// Bound for the global sync log. A cursor older than the retained window is
/// expected to full-resync; this keeps memory and persisted state finite.
pub const MAX_CHANGES: usize = 10_000;

mod export;
mod page_snapshot;

pub use export::{
    export_tree, export_workspace_content, page_markdown, people_csv, people_markdown,
};

pub use crate::model::{Access, PageVersion};
pub use page_snapshot::{PageSnapshot, SnapshotEncodingError};

/// Role of an account inside a workspace. Mirrors the "Membership Type" field
/// of a People entry (e.g. "Workspace owner").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Owner,
    Admin,
    Member,
    Guest,
}

impl Role {
    /// Whether this role can assign or manage a role in the workspace roster.
    pub fn can_manage(self, target: Self) -> bool {
        match self {
            Self::Owner => target != Self::Owner,
            Self::Admin => matches!(target, Self::Member | Self::Guest),
            _ => false,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Role::Owner => "Workspace owner",
            Role::Admin => "Workspace admin",
            Role::Member => "Member",
            Role::Guest => "Guest",
        }
    }
}

/// Resolve the general ("everyone") access for a page from a share list.
///
/// Page-specific general rules win over the workspace-general rule; an empty
/// list means no access. Used by the Share dialog (spec-023).
pub fn general_access(shares: &[Share], page_id: &str) -> Access {
    let is_general =
        |share: &&Share| share.subject == "*" || share.subject == "Everyone at workspace";
    if let Some(share) = shares
        .iter()
        .find(|share| share.page_id == page_id && is_general(share))
    {
        return share.access;
    }
    shares
        .iter()
        .find(|share| share.page_id == "*" && is_general(share))
        .map(|share| share.access)
        .unwrap_or(Access::None)
}

/// An account / member of the workspace (one row of the People directory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    share_name: Option<String>,
}

impl Member {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        email: impl Into<String>,
        role: Role,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            email: email.into(),
            role,
            share_name: None,
        }
    }

    pub(crate) fn share_name(&self) -> &str {
        self.share_name.as_deref().unwrap_or(&self.name)
    }

    pub(crate) fn set_preferred_name(&mut self, name: &str) {
        self.share_name.get_or_insert_with(|| self.name.clone());
        self.name = name.to_string();
    }
}

/// The `POST /api/members` request body (invite a member).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberDraft {
    pub name: String,
    pub email: String,
    pub role: Role,
}

/// Request to add someone to the roster and, if needed, invite them to register.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInvitationInput {
    pub email: String,
    pub role: Role,
    #[serde(default)]
    pub message: String,
}

/// Result of adding a person to the workspace roster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInvitation {
    pub member: Member,
    pub token: Option<String>,
    pub expires_at: Option<String>,
    pub email_queued: bool,
}

/// A permission grant. `page_id == "*"` is a workspace-wide (general) rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub page_id: String,
    pub subject: String,
    pub access: Access,
}

/// The kind of mutation recorded in the sync log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeOp {
    Create,
    Update,
    Delete,
    Replace,
}

/// One entry of the versioned change log used to synchronize edited docs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub seq: u64,
    pub page_id: String,
    pub op: ChangeOp,
    pub actor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurred_at: Option<i64>,
}

/// Exact page scope of one committed mutation used by incremental remote
/// confirmation (spec 0819). Recorded from the shared workspace mutation plan
/// so descendants, parent markers and removed pages travel with the change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmationScope {
    pub seq: u64,
    #[serde(default)]
    pub changed_pages: Vec<String>,
    #[serde(default)]
    pub removed_pages: Vec<String>,
    #[serde(default)]
    pub order_changed: bool,
    #[serde(default)]
    pub metadata_changed: bool,
}

/// A page of the sync log: all changes after a cursor plus the new cursor.
///
/// `reset_required` means the cursor is older than the retained window, so the
/// client must download a full workspace snapshot before continuing
/// (spec-139).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncBatch {
    pub cursor: u64,
    pub changes: Vec<Change>,
    #[serde(default)]
    pub oldest_seq: Option<u64>,
    #[serde(default)]
    pub reset_required: bool,
}

/// Categories of real-time message carried over the WebSocket channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RealtimeKind {
    Presence,
    Edit,
    Awareness,
    Sync,
}

/// One real-time collaboration message (the decided API payload).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealtimeEvent {
    pub kind: RealtimeKind,
    pub page_id: String,
    pub actor: String,
    pub payload: String,
}

/// The decided real-time transport contract, exposed at `GET /api/realtime`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealtimeContract {
    pub transport: String,
    pub channel: String,
    pub events: Vec<String>,
    pub conflict_resolution: String,
    #[serde(default)]
    pub resume: String,
    #[serde(default)]
    pub messages: Vec<String>,
}

/// Decided real-time API. Kept as data so the client and server share one
/// source of truth (DRY) instead of duplicating the protocol description.
pub fn realtime_contract() -> RealtimeContract {
    RealtimeContract {
        transport: "WebSocket over TLS, behind the self-hosted reverse proxy".to_string(),
        channel: "/ws/workspace/{workspace_id}?ticket=<ticket>&since=<seq>".to_string(),
        events: vec![
            "presence".to_string(),
            "change".to_string(),
            "edit".to_string(),
            "awareness".to_string(),
            "sync".to_string(),
        ],
        conflict_resolution:
            "CRDT-ready: versioned change feed and If-Match today; Yrs/automerge merge is staged"
                .to_string(),
        resume: "Reconnect with ?since=<last seq>; the server replays changes after that cursor."
            .to_string(),
        messages: vec![
            "ready".to_string(),
            "change".to_string(),
            "comment_created".to_string(),
            "presence".to_string(),
            "pong".to_string(),
            "error".to_string(),
        ],
    }
}

/// One file of a workspace export (in-memory; no filesystem access here).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportFile {
    pub path: String,
    pub content: String,
}

impl ExportFile {
    fn new(path: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            content: content.into(),
        }
    }
}

/// Inactive catalog entries retain their own opaque records in the same durable snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct CatalogEncryption {
    /// Public signed device directory for E2EE workspaces (spec 605).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "load_device_directory")]
    e2ee_devices: Vec<crate::model::DeviceRecord>,
    /// Optional opaque recovery-key envelope (spec 605).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    e2ee_recovery: Option<crate::model::EncryptedRecoveryRecord>,
    /// Pending code-confirmed device verification challenges (spec 616).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    e2ee_verifications: Vec<crate::model::DeviceVerificationChallenge>,
    /// Client-encrypted page records in E2EE mode (spec 606).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    e2ee_pages: std::collections::BTreeMap<String, crate::model::EncryptedE2eePage>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    mls_pages: std::collections::BTreeMap<String, crate::e2ee::sharing::MlsGroupState>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    mls_packages: std::collections::BTreeMap<String, crate::e2ee::sharing::MlsPackage>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    consumed_mls_packages: std::collections::BTreeSet<String>,
    #[serde(default)]
    encrypted_catalog_seq: u64,
    #[serde(default, skip_serializing_if = "std::collections::VecDeque::is_empty")]
    encrypted_catalog_changes:
        std::collections::VecDeque<crate::e2ee::catalog::EncryptedCatalogChange>,
}

/// All collaboration state owned by the server: accounts, permissions, sync log,
/// and per-page version history. Persistence of this state is a separate store
/// adapter behind the `WorkspaceStore` seam; the domain itself is pure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabState {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    inactive_encryption: std::collections::BTreeMap<String, CatalogEncryption>,
    pub members: Vec<Member>,
    pub shares: Vec<Share>,
    pub changes: std::collections::VecDeque<Change>,
    #[serde(default, skip_serializing_if = "std::collections::VecDeque::is_empty")]
    pub(crate) confirmation_scopes: std::collections::VecDeque<ConfirmationScope>,
    /// Highest edit revision ever used by a deleted page id. Recreating that
    /// id starts above the tombstone so stale pre-delete tokens stay rejected
    /// (R33-02, spec 0841).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) page_revision_tombstones: std::collections::BTreeMap<String, u64>,
    pub next_seq: u64,
    /// Bumped by every recorded change; keys the read snapshot cache
    /// (spec-150).
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub versions: Vec<PageVersion>,
    #[serde(default)]
    pub webhooks: Vec<WebhookSubscription>,
    #[serde(default)]
    pub webhook_deliveries: Vec<WebhookDelivery>,
    /// Aggregated events waiting for the delivery worker. Persisted so a
    /// restart does not lose pending webhooks.
    #[serde(default)]
    pub webhook_queue: Vec<WebhookEvent>,
    /// Pending self-registration invitations; only the token hash is stored
    /// (spec-155).
    #[serde(default)]
    pub invites: Vec<Invite>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) email_notification_members: std::collections::BTreeSet<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) profile_avatars: std::collections::BTreeMap<String, crate::model::ProfileAvatar>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) weekly_digests: std::collections::BTreeMap<String, DigestSchedule>,
    #[serde(default)]
    pub(crate) page_update_digests: std::collections::BTreeMap<String, DigestSchedule>,
    #[serde(default)]
    pub(crate) page_follows: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    /// Durable cross-store membership/account reconciliation state (spec 463).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub membership_recoveries: Vec<MembershipRecovery>,
    /// Public signed device directory for E2EE workspaces (spec 605).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "load_device_directory")]
    pub e2ee_devices: Vec<crate::model::DeviceRecord>,
    /// Optional opaque recovery-key envelope (spec 605).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e2ee_recovery: Option<crate::model::EncryptedRecoveryRecord>,
    /// Pending code-confirmed device verification challenges (spec 616).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub e2ee_verifications: Vec<crate::model::DeviceVerificationChallenge>,
    /// Client-encrypted page records in E2EE mode (spec 606).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub e2ee_pages: std::collections::BTreeMap<String, crate::model::EncryptedE2eePage>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub mls_pages: std::collections::BTreeMap<String, crate::e2ee::sharing::MlsGroupState>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub mls_packages: std::collections::BTreeMap<String, crate::e2ee::sharing::MlsPackage>,
    /// Consumed KeyPackage references indexed beyond retained history (spec 0661).
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub consumed_mls_packages: std::collections::BTreeSet<String>,
    /// Monotonic cursor for encrypted catalog changes (spec 0660).
    #[serde(default)]
    pub encrypted_catalog_seq: u64,
    #[serde(default, skip_serializing_if = "std::collections::VecDeque::is_empty")]
    pub encrypted_catalog_changes:
        std::collections::VecDeque<crate::e2ee::catalog::EncryptedCatalogChange>,
}

/// Pending reconciliation between the roster and the auth store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MembershipRecovery {
    /// The roster no longer contains `member_id`, but its account/sessions remain.
    PendingAccountRemoval { member_id: String },
    /// A reinvited member must take ownership of an orphaned account by email.
    PendingAccountReassignment {
        previous_member_id: String,
        new_member_id: String,
        email: String,
    },
    /// Old member sessions must be revoked after a removal or reassignment.
    PendingSessionCleanup { member_id: String },
    /// Terminal marker used by reconciliation logic; completed records are not stored.
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DigestSchedule {
    pub start: i64,
    pub due: i64,
    #[serde(default)]
    pub attempt: Option<DigestAttempt>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DigestAttempt {
    pub recipient: String,
    pub pages: Vec<String>,
    pub expires: i64,
    pub retry: i64,
}

impl CollabState {
    /// Detect page ids and directory changes that affect the encrypted catalog.
    pub(crate) fn encrypted_catalog_diff(
        before: &Self,
        after: &Self,
    ) -> Option<(Vec<String>, bool)> {
        let mut pages = std::collections::BTreeSet::new();
        for (page, record) in &before.e2ee_pages {
            if after.e2ee_pages.get(page) != Some(record) {
                pages.insert(page.clone());
            }
        }
        for page in after.e2ee_pages.keys() {
            if !before.e2ee_pages.contains_key(page) {
                pages.insert(page.clone());
            }
        }
        for (page, group) in &before.mls_pages {
            if after.mls_pages.get(page) != Some(group) {
                pages.insert(page.clone());
            }
        }
        for page in after.mls_pages.keys() {
            if !before.mls_pages.contains_key(page) {
                pages.insert(page.clone());
            }
        }
        let directory_changed = before.members != after.members
            || before.shares != after.shares
            || before.e2ee_devices != after.e2ee_devices
            || before.mls_packages != after.mls_packages;
        if pages.is_empty() && !directory_changed {
            return None;
        }
        Some((pages.into_iter().collect(), directory_changed))
    }

    pub(crate) fn record_encrypted_catalog_change(
        &mut self,
        pages: Vec<String>,
        directory_changed: bool,
    ) {
        if pages.is_empty() && !directory_changed {
            return;
        }
        self.encrypted_catalog_seq = self.encrypted_catalog_seq.saturating_add(1);
        let change = crate::e2ee::catalog::EncryptedCatalogChange {
            seq: self.encrypted_catalog_seq,
            pages,
            directory_changed,
        };
        self.encrypted_catalog_changes.push_back(change);
        const MAX_ENCRYPTED_CATALOG_CHANGES: usize = 2048;
        while self.encrypted_catalog_changes.len() > MAX_ENCRYPTED_CATALOG_CHANGES {
            self.encrypted_catalog_changes.pop_front();
        }
    }

    /// Return `(cursor, reset_required, changed_page_ids)` since one cursor.
    pub(crate) fn encrypted_catalog_since(&self, since: u64) -> (u64, bool, Vec<String>) {
        let cursor = self.encrypted_catalog_seq;
        if since > cursor {
            return (cursor, true, Vec::new());
        }
        if since == cursor {
            return (cursor, false, Vec::new());
        }
        let oldest = self
            .encrypted_catalog_changes
            .front()
            .map(|change| change.seq);
        if oldest.is_none_or(|oldest| oldest > since + 1) {
            return (cursor, true, Vec::new());
        }
        let mut pages = std::collections::BTreeSet::new();
        for change in self
            .encrypted_catalog_changes
            .iter()
            .filter(|c| c.seq > since)
        {
            if change.directory_changed {
                return (cursor, true, Vec::new());
            }
            pages.extend(change.pages.iter().cloned());
        }
        (cursor, false, pages.into_iter().collect())
    }
}

impl Default for CollabState {
    fn default() -> Self {
        Self::new()
    }
}

/// One pending self-registration invitation (spec-155).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub member_id: String,
    pub email: String,
    /// SHA-256 of the one-time token; the raw token is returned once.
    pub token_hash: String,
    pub created_at: String,
    pub expires_at: String,
}

impl CollabState {
    pub(crate) fn switch_encryption(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        let mut records = self.inactive_encryption.remove(new).unwrap_or_default();
        std::mem::swap(&mut records.e2ee_devices, &mut self.e2ee_devices);
        std::mem::swap(&mut records.e2ee_recovery, &mut self.e2ee_recovery);
        std::mem::swap(
            &mut records.e2ee_verifications,
            &mut self.e2ee_verifications,
        );
        std::mem::swap(&mut records.e2ee_pages, &mut self.e2ee_pages);
        std::mem::swap(&mut records.mls_pages, &mut self.mls_pages);
        std::mem::swap(&mut records.mls_packages, &mut self.mls_packages);
        std::mem::swap(
            &mut records.consumed_mls_packages,
            &mut self.consumed_mls_packages,
        );
        std::mem::swap(
            &mut records.encrypted_catalog_seq,
            &mut self.encrypted_catalog_seq,
        );
        std::mem::swap(
            &mut records.encrypted_catalog_changes,
            &mut self.encrypted_catalog_changes,
        );
        if records != CatalogEncryption::default() {
            self.inactive_encryption.insert(old.to_owned(), records);
        }
    }

    /// A neutral demo workspace: one owner and two guests, with a general
    /// "everyone" share. No real identities are used (clean room).
    pub fn new() -> Self {
        Self {
            members: vec![
                Member::new(
                    "m-owner",
                    "Workspace Owner",
                    "owner@workspace.local",
                    Role::Owner,
                ),
                Member::new(
                    "m-guest-1",
                    "Alex Rivera",
                    "alex@workspace.local",
                    Role::Guest,
                ),
                Member::new("m-guest-2", "Sam Lee", "sam@workspace.local", Role::Guest),
            ],
            shares: vec![Share {
                page_id: "*".to_string(),
                subject: "Everyone at workspace".to_string(),
                access: Access::Full,
            }],
            changes: std::collections::VecDeque::new(),
            confirmation_scopes: std::collections::VecDeque::new(),
            page_revision_tombstones: std::collections::BTreeMap::new(),
            next_seq: 1,
            version: 0,
            versions: Vec::new(),
            webhooks: Vec::new(),
            webhook_deliveries: Vec::new(),
            webhook_queue: Vec::new(),
            invites: Vec::new(),
            email_notification_members: Default::default(),
            profile_avatars: Default::default(),
            weekly_digests: Default::default(),
            page_update_digests: Default::default(),
            page_follows: Default::default(),
            membership_recoveries: Vec::new(),
            inactive_encryption: Default::default(),
            e2ee_devices: Vec::new(),
            e2ee_recovery: None,
            e2ee_verifications: Vec::new(),
            e2ee_pages: Default::default(),
            mls_pages: Default::default(),
            mls_packages: Default::default(),
            consumed_mls_packages: Default::default(),
            encrypted_catalog_seq: 0,
            encrypted_catalog_changes: Default::default(),
        }
    }

    pub fn owner_id(&self) -> String {
        self.members
            .iter()
            .find(|m| m.role == Role::Owner)
            .map(|m| m.id.clone())
            .unwrap_or_else(|| "owner".to_string())
    }

    /// Invite (register) a member and return the created account.
    pub fn invite(&mut self, draft: MemberDraft) -> Member {
        let member = Member::new(
            format!("m-{}", uuid::Uuid::new_v4()),
            draft.name,
            draft.email,
            draft.role,
        );
        self.members.push(member.clone());
        member
    }

    /// Issue a one-time registration token for an existing member.
    pub fn create_invite(&mut self, member_id: &str) -> Option<(String, String)> {
        let member = self
            .members
            .iter()
            .find(|member| member.id == member_id)?
            .clone();
        let token = format!("inv_{}", uuid::Uuid::new_v4());
        let created_at = crate::model::now_iso();
        let expires_at = crate::model::format_timestamp_rfc3339(
            jiff::Timestamp::now() + jiff::SignedDuration::from_hours(7 * 24),
        );
        self.invites.retain(|invite| invite.member_id != member.id);
        self.invites.push(Invite {
            member_id: member.id,
            email: member.email,
            token_hash: crate::auth::hash_token(&token),
            created_at,
            expires_at: expires_at.clone(),
        });
        Some((token, expires_at))
    }

    /// Whether `token` is a live invitation for `email`.
    pub fn invite_valid(&self, token: &str, email: &str) -> bool {
        let hash = crate::auth::hash_token(token);
        self.invites.iter().any(|invite| {
            invite.token_hash == hash
                && invite.email.eq_ignore_ascii_case(email)
                && invite
                    .expires_at
                    .parse::<jiff::Timestamp>()
                    .map(|expires| expires > jiff::Timestamp::now())
                    .unwrap_or(false)
        })
    }

    /// Invalidate the invitation after a successful registration.
    pub fn consume_invite(&mut self, token: &str, email: &str) {
        let hash = crate::auth::hash_token(token);
        self.invites.retain(|invite| {
            !(invite.token_hash == hash && invite.email.eq_ignore_ascii_case(email))
        });
    }

    /// Upsert a permission grant for a (page, subject) pair.
    pub fn set_access(&mut self, share: Share) {
        if let Some(slot) = self
            .shares
            .iter_mut()
            .find(|s| s.page_id == share.page_id && s.subject == share.subject)
        {
            *slot = share;
        } else {
            self.shares.push(share);
        }
    }

    /// All grants relevant to one page (page-specific plus general rules).
    pub fn shares_for(&self, page_id: &str) -> Vec<Share> {
        self.shares
            .iter()
            .filter(|s| s.page_id == page_id || s.page_id == "*")
            .cloned()
            .collect()
    }

    /// Resolve the effective access for a subject on a page (most specific
    /// first, then page-general, then workspace-general).
    pub fn access_for(&self, page_id: &str, subject: &str) -> Access {
        let specific = self
            .shares
            .iter()
            .find(|s| s.page_id == page_id && s.subject == subject);
        if let Some(s) = specific {
            return s.access;
        }
        let page_general = self.shares.iter().find(|s| {
            s.page_id == page_id && (s.subject == "*" || s.subject == "Everyone at workspace")
        });
        if let Some(s) = page_general {
            return s.access;
        }
        let workspace = self.shares.iter().find(|s| s.page_id == "*");
        if let Some(s) = workspace {
            return s.access;
        }
        Access::None
    }

    pub fn can_write(&self, page_id: &str, subject: &str) -> bool {
        self.access_for(page_id, subject).can_write()
    }

    /// Append one entry to the versioned sync log.
    pub fn record(&mut self, op: ChangeOp, page_id: &str, actor: &str) -> Change {
        let change = Change {
            seq: self.next_seq,
            page_id: page_id.to_string(),
            op,
            actor: actor.to_string(),
            occurred_at: Some(jiff::Timestamp::now().as_second()),
        };
        self.next_seq += 1;
        self.version = self.version.wrapping_add(1);
        self.changes.push_back(change.clone());
        if self.changes.len() > MAX_CHANGES {
            let excess = self.changes.len() - MAX_CHANGES;
            self.changes.drain(0..excess);
        }
        let oldest_seq = self
            .changes
            .front()
            .map(|entry| entry.seq)
            .unwrap_or(self.next_seq);
        while self
            .confirmation_scopes
            .front()
            .is_some_and(|scope| scope.seq < oldest_seq)
        {
            self.confirmation_scopes.pop_front();
        }
        change
    }

    /// Record the canonical page scope for one committed change (spec 0819).
    pub(crate) fn record_confirmation_scope(
        &mut self,
        seq: u64,
        plan: &crate::model::WorkspaceMutationPlan,
    ) {
        if self
            .confirmation_scopes
            .iter()
            .any(|scope| scope.seq == seq)
        {
            return;
        }
        self.confirmation_scopes.push_back(ConfirmationScope {
            seq,
            changed_pages: plan.changed_pages.clone(),
            removed_pages: plan.removed_pages.clone(),
            order_changed: plan.order_changed,
            metadata_changed: plan.metadata_changed,
        });
        while self.confirmation_scopes.len() > MAX_CHANGES {
            self.confirmation_scopes.pop_front();
        }
    }

    /// Remember the revision of a deleted page identity (spec 0841).
    pub(crate) fn record_page_revision_tombstone(&mut self, page_id: &str, revision: u64) {
        self.page_revision_tombstones
            .entry(page_id.to_string())
            .and_modify(|known| *known = (*known).max(revision))
            .or_insert(revision);
    }

    /// First edit revision for a newly created or recreated page id.
    pub(crate) fn initial_page_edit_revision(&self, page_id: &str) -> u64 {
        self.page_revision_tombstones
            .get(page_id)
            .map_or(0, |revision| revision.saturating_add(1))
    }

    /// Return the union of exact changed/removed page ids since one cursor.
    /// Missing scope metadata fails closed and requests a full snapshot.
    pub(crate) fn confirmation_delta_since(
        &self,
        since: u64,
    ) -> (u64, bool, Vec<String>, Vec<String>) {
        let batch = self.changes_since(since);
        let cursor = batch.cursor;
        let mut reset_required = batch.reset_required || since > cursor;
        let mut changed = Vec::new();
        let mut removed = Vec::new();
        for change in &batch.changes {
            if change.page_id.starts_with("__") || matches!(change.op, ChangeOp::Delete) {
                reset_required = true;
                continue;
            }
            let Some(scope) = self
                .confirmation_scopes
                .iter()
                .find(|scope| scope.seq == change.seq)
            else {
                reset_required = true;
                continue;
            };
            for id in &scope.changed_pages {
                if !changed.contains(id) {
                    changed.push(id.clone());
                }
            }
            for id in &scope.removed_pages {
                if !removed.contains(id) {
                    removed.push(id.clone());
                }
            }
        }
        if reset_required {
            changed.clear();
            removed.clear();
        }
        (cursor, reset_required, changed, removed)
    }

    /// Store a page snapshot in version history.
    pub fn record_version(&mut self, page: &crate::model::Page, actor: &str) {
        let snapshot = Arc::new(PageSnapshot::record(page));
        let version = self
            .versions
            .iter()
            .filter(|v| v.page_id == page.id)
            .map(|v| v.version)
            .max()
            .unwrap_or(0)
            + 1;
        self.versions.push(PageVersion {
            version,
            page_id: page.id.clone(),
            title: page.title.clone(),
            actor: actor.to_string(),
            updated_at: page.updated_at.clone(),
            snapshot,
        });

        // Prune the oldest snapshots for this page only (spec-022).
        let mut excess = self
            .versions
            .iter()
            .filter(|v| v.page_id == page.id)
            .count()
            .saturating_sub(MAX_VERSIONS_PER_PAGE);
        let mut index = 0;
        while index < self.versions.len() && excess > 0 {
            if self.versions[index].page_id == page.id {
                self.versions.remove(index);
                excess -= 1;
            } else {
                index += 1;
            }
        }
    }

    pub fn versions_for(&self, page_id: &str) -> Vec<PageVersion> {
        let mut items: Vec<PageVersion> = self
            .versions
            .iter()
            .filter(|v| v.page_id == page_id)
            .cloned()
            .collect();
        items.sort_by_key(|v| std::cmp::Reverse(v.version));
        items
    }

    /// Return only changes newer than `since`, plus the new cursor.
    pub fn changes_since(&self, since: u64) -> SyncBatch {
        let oldest_seq = self.changes.front().map(|change| change.seq);
        let reset_required = oldest_seq.is_some_and(|oldest| since.saturating_add(1) < oldest);
        let changes = self
            .changes
            .iter()
            .filter(|c| c.seq > since)
            .cloned()
            .collect();
        SyncBatch {
            cursor: self.next_seq.saturating_sub(1),
            changes,
            oldest_seq,
            reset_required,
        }
    }
}

/// Only persisted pre-616 directories lack both trust fields. An explicit
/// null is a modern pending record and must survive round trips unchanged.
fn load_device_directory<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<Vec<crate::model::DeviceRecord>, D::Error> {
    let mut members = std::collections::BTreeSet::new();
    Vec::<serde_json::Value>::deserialize(reader)?
        .into_iter()
        .map(|value| {
            let legacy = value.get("trusted_at").is_none() && value.get("trusted_by").is_none();
            let mut device: crate::model::DeviceRecord =
                serde_json::from_value(value.clone()).map_err(serde::de::Error::custom)?;
            if members.insert((device.workspace_id.clone(), device.member_id.clone()))
                && legacy
                && device.approved_by.is_none()
                && device.approval_signature.is_none()
                && device.revoked_at.is_none()
                && device.key_envelope.is_some()
            {
                let enrollment = serde_json::from_value(value).map_err(serde::de::Error::custom)?;
                if crate::model::verify_device_self_enrollment(
                    &enrollment,
                    &device.workspace_id,
                    &device.member_id,
                )
                .is_ok()
                {
                    device.trusted_at = Some(device.created_at.clone());
                    device.trusted_by = Some(device.device_id.clone());
                }
            }
            Ok(device)
        })
        .collect()
}
