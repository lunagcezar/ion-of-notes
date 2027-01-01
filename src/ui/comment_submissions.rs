//! Bounded, session-scoped storage for pending desktop comment submissions
//! (spec 0766).

use crate::client::{ClientError, CommentSubmission};
use crate::model::CommentInput;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const DEFAULT_COMMENT_SUBMISSION_ENTRIES: usize = 64;
pub const DEFAULT_COMMENT_SUBMISSION_BYTES: usize = 512 * 1024;
pub const DEFAULT_COMMENT_SUBMISSION_RETENTION_SECS: u64 = 24 * 60 * 60;
const ENTRY_OVERHEAD_BYTES: usize = 192;
/// Space reserved inside every entry for bounded recovery metadata (upload and
/// comment ids, operation identity and confirmation state) so progress never
/// needs to evict or discard the data required to resume after local files move
/// (spec 0802).
const RECOVERY_METADATA_RESERVE_BYTES: usize = 512;

/// Observable bounds and activity of the desktop submission registry without
/// exposing comment content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommentSubmissionRegistryStats {
    pub entries: usize,
    pub bytes: usize,
    pub in_flight: usize,
    pub outcome_unknown: usize,
    pub max_entries: usize,
    pub max_bytes: usize,
    pub retention_secs: u64,
    pub evicted: u64,
    pub expired: u64,
    pub rejected: u64,
}

/// Lifecycle of one retained submission. Both in-flight and outcome-unknown
/// entries stay protected from eviction and expiry because discarding their
/// operation identity could duplicate a committed upload or comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentSubmissionLifecycle {
    InFlight,
    OutcomeUnknown,
    Settled,
}

struct RegisteredSubmission {
    submission: CommentSubmission,
    bytes: usize,
    inserted_at: Instant,
    attempt_in_flight: bool,
    /// Durable knowledge that a prior attempt may have reached the server.
    /// It survives later retry attempts and local queue failures until the
    /// operation is confirmed, rejected or explicitly cancelled (spec 0801).
    outcome_unknown: bool,
}

impl RegisteredSubmission {
    fn can_evict(&self) -> bool {
        !self.attempt_in_flight && !self.outcome_unknown
    }

    fn lifecycle(&self) -> CommentSubmissionLifecycle {
        if self.outcome_unknown {
            CommentSubmissionLifecycle::OutcomeUnknown
        } else if self.attempt_in_flight {
            CommentSubmissionLifecycle::InFlight
        } else {
            CommentSubmissionLifecycle::Settled
        }
    }
}

/// Bounded intent-keyed registry owned by the desktop application.
pub struct CommentSubmissionRegistry {
    entries: BTreeMap<String, RegisteredSubmission>,
    bytes: usize,
    scope: String,
    max_entries: usize,
    max_bytes: usize,
    retention: Duration,
    evicted: u64,
    expired: u64,
    rejected: u64,
}

impl Default for CommentSubmissionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl CommentSubmissionRegistry {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            bytes: 0,
            scope: String::new(),
            max_entries: DEFAULT_COMMENT_SUBMISSION_ENTRIES,
            max_bytes: DEFAULT_COMMENT_SUBMISSION_BYTES,
            retention: Duration::from_secs(DEFAULT_COMMENT_SUBMISSION_RETENTION_SECS),
            evicted: 0,
            expired: 0,
            rejected: 0,
        }
    }

    pub fn configure(&mut self, max_entries: usize, max_bytes: usize, retention: Duration) {
        self.max_entries = max_entries.max(1);
        self.max_bytes = max_bytes.max(1);
        self.retention = retention;
        self.prune_expired(Instant::now());
        while self.entries.len() > self.max_entries || self.bytes > self.max_bytes {
            if !self.evict_oldest(None) {
                break;
            }
        }
        // A lower configured budget cannot discard protected recovery state;
        // keep the accounting invariant by recording at least the protected
        // entries' actual footprint as the effective bound.
        self.max_entries = self.max_entries.max(self.entries.len());
        self.max_bytes = self.max_bytes.max(self.bytes);
    }

    /// Clear retained submissions when the active workspace, account or
    /// transport scope changes (spec 0766).
    pub fn switch_scope(&mut self, scope: &str) {
        if self.scope != scope {
            self.entries.clear();
            self.bytes = 0;
            self.scope = scope.to_string();
        }
    }

    pub fn key_for(
        &self,
        page_id: &str,
        input: &CommentInput,
        attachment_path: Option<&str>,
    ) -> String {
        let mut hasher = Sha256::new();
        for part in [
            self.scope.as_bytes(),
            page_id.as_bytes(),
            attachment_path.unwrap_or_default().as_bytes(),
            serde_json::to_string(input).unwrap_or_default().as_bytes(),
        ] {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part);
        }
        format!("{:x}", hasher.finalize())
    }

    fn estimate_bytes(submission: &CommentSubmission) -> usize {
        let recovery_metadata = submission
            .created_upload
            .as_ref()
            .map_or(0, |upload| upload.id.len() + 64)
            + submission
                .confirmed_upload
                .as_ref()
                .map_or(0, |upload| upload.id.len() + 64)
            + submission
                .attachment
                .as_ref()
                .map_or(0, |attachment| attachment.file_upload_id.len() + 16)
            + submission
                .comment
                .as_ref()
                .map_or(0, |comment| comment.id.len() + 128)
            + submission.attachment_digest.map_or(0, |_| 32)
            + submission.attachment_content_length.map_or(0, |_| 8)
            + submission.send_pending_fingerprint.map_or(0, |_| 32);
        ENTRY_OVERHEAD_BYTES
            + serde_json::to_vec(&submission.input).map_or(0, |bytes| bytes.len())
            + submission
                .attachment_path
                .as_ref()
                .map_or(0, |path| path.to_string_lossy().len())
            + recovery_metadata.max(RECOVERY_METADATA_RESERVE_BYTES)
    }

    /// Begin or resume one intent. In-flight entries are protected from
    /// eviction; new intents apply backpressure instead of growing the store.
    pub fn begin(
        &mut self,
        key: String,
        input: CommentInput,
        attachment_path: Option<String>,
        now: Instant,
    ) -> Result<CommentSubmission, &'static str> {
        self.prune_expired(now);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.attempt_in_flight = true;
            return Ok(entry.submission.clone());
        }
        let submission = CommentSubmission::new(input, attachment_path.map(Into::into));
        let bytes = Self::estimate_bytes(&submission);
        if bytes > self.max_bytes
            || self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(bytes) > self.max_bytes
        {
            self.make_room(bytes, None);
        }
        if bytes > self.max_bytes
            || self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(bytes) > self.max_bytes
        {
            self.rejected = self.rejected.saturating_add(1);
            return Err("comment submission registry is full of in-flight intents");
        }
        self.bytes = self.bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            RegisteredSubmission {
                submission: submission.clone(),
                bytes,
                inserted_at: now,
                attempt_in_flight: true,
                outcome_unknown: false,
            },
        );
        Ok(submission)
    }

    /// Retain updated submission progress after a failed attempt whose outcome
    /// may be unknown. The entry stays protected from eviction and expiry so a
    /// retry keeps its operation identity and cannot duplicate a committed
    /// upload or comment (spec 0782).
    pub fn store_failure(&mut self, key: String, submission: CommentSubmission) {
        self.store_progress(key, submission, true);
    }

    /// Retain progress for a failure that is known not to have reached the
    /// server (for example a full worker queue). Such an entry may be evicted
    /// or expired under budget pressure.
    pub fn store_settled_failure(&mut self, key: String, submission: CommentSubmission) {
        self.store_progress(key, submission, false);
    }

    fn store_progress(&mut self, key: String, submission: CommentSubmission, uncertain: bool) {
        let bytes = Self::estimate_bytes(&submission);
        if let Some(entry) = self.entries.get(&key) {
            let old_bytes = entry.bytes;
            if bytes <= self.max_bytes {
                let growth = bytes.saturating_sub(old_bytes);
                if growth > 0 {
                    self.make_room(growth, Some(&key));
                }
                let fits =
                    self.bytes.saturating_sub(old_bytes).saturating_add(bytes) <= self.max_bytes;
                if fits {
                    let entry = self.entries.get_mut(&key).expect("existing entry");
                    self.bytes = self.bytes.saturating_sub(old_bytes);
                    entry.submission = submission;
                    entry.bytes = bytes;
                    entry.attempt_in_flight = false;
                    if uncertain {
                        entry.outcome_unknown = true;
                    }
                    self.bytes = self.bytes.saturating_add(bytes);
                    return;
                }
            }
            // The updated progress cannot fit without evicting protected
            // intents or exceeding the byte budget. Keep the previous
            // idempotent submission snapshot and still record its lifecycle.
            if let Some(entry) = self.entries.get_mut(&key) {
                entry.attempt_in_flight = false;
                if uncertain {
                    entry.outcome_unknown = true;
                }
            }
            self.rejected = self.rejected.saturating_add(1);
            return;
        }
        if bytes > self.max_bytes {
            self.rejected = self.rejected.saturating_add(1);
            return;
        }
        self.make_room(bytes, None);
        if self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(bytes) > self.max_bytes
        {
            self.rejected = self.rejected.saturating_add(1);
            return;
        }
        self.bytes = self.bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            RegisteredSubmission {
                submission,
                bytes,
                inserted_at: Instant::now(),
                attempt_in_flight: false,
                outcome_unknown: uncertain,
            },
        );
    }

    pub fn lifecycle(&self, key: &str) -> Option<CommentSubmissionLifecycle> {
        self.entries.get(key).map(RegisteredSubmission::lifecycle)
    }

    /// Remove a completed or permanently rejected intent.
    pub fn complete(&mut self, key: &str) -> bool {
        if let Some(entry) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(entry.bytes);
            true
        } else {
            false
        }
    }

    pub fn may_evict(&self, key: &str) -> bool {
        self.entries
            .get(key)
            .is_some_and(RegisteredSubmission::can_evict)
    }

    fn make_room(&mut self, needed: usize, protected_key: Option<&str>) {
        while self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(needed) > self.max_bytes
        {
            if !self.evict_oldest(protected_key) {
                break;
            }
        }
    }

    fn evict_oldest(&mut self, protected_key: Option<&str>) -> bool {
        let oldest = self
            .entries
            .iter()
            .filter(|(key, entry)| {
                entry.can_evict() && protected_key.is_none_or(|protected| protected != key.as_str())
            })
            .min_by_key(|(_, entry)| entry.inserted_at)
            .map(|(key, _)| key.clone());
        let Some(key) = oldest else {
            return false;
        };
        if let Some(entry) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(entry.bytes);
            self.evicted = self.evicted.saturating_add(1);
            true
        } else {
            false
        }
    }

    fn prune_expired(&mut self, now: Instant) {
        let retention = self.retention;
        let expired: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                entry.can_evict() && now.duration_since(entry.inserted_at) >= retention
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired {
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                self.expired = self.expired.saturating_add(1);
            }
        }
    }

    pub fn stats(&mut self, now: Instant) -> CommentSubmissionRegistryStats {
        self.prune_expired(now);
        CommentSubmissionRegistryStats {
            entries: self.entries.len(),
            bytes: self.bytes,
            in_flight: self
                .entries
                .values()
                .filter(|entry| entry.attempt_in_flight)
                .count(),
            outcome_unknown: self
                .entries
                .values()
                .filter(|entry| entry.outcome_unknown)
                .count(),
            max_entries: self.max_entries,
            max_bytes: self.max_bytes,
            retention_secs: self.retention.as_secs(),
            evicted: self.evicted,
            expired: self.expired,
            rejected: self.rejected,
        }
    }
}

/// Whether a client error is a definitive rejection whose retained submission
/// should be discarded instead of retried with the same intent (spec 0766).
pub fn is_permanent_comment_error(error: &ClientError) -> bool {
    let classified = crate::client::CommentOperationError::classify(error);
    classified.is_permanent() || classified.is_local_rejection()
}
