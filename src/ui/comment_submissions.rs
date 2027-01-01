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

/// Observable bounds and activity of the desktop submission registry without
/// exposing comment content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommentSubmissionRegistryStats {
    pub entries: usize,
    pub bytes: usize,
    pub in_flight: usize,
    pub max_entries: usize,
    pub max_bytes: usize,
    pub retention_secs: u64,
    pub evicted: u64,
    pub expired: u64,
    pub rejected: u64,
}

struct RegisteredSubmission {
    submission: CommentSubmission,
    bytes: usize,
    inserted_at: Instant,
    in_flight: bool,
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
            if !self.evict_oldest() {
                break;
            }
        }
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
        ENTRY_OVERHEAD_BYTES
            + serde_json::to_vec(&submission.input).map_or(0, |bytes| bytes.len())
            + submission
                .attachment_path
                .as_ref()
                .map_or(0, |path| path.to_string_lossy().len())
            + submission
                .created_upload
                .as_ref()
                .map_or(0, |upload| upload.id.len() + 64)
            + submission
                .confirmed_upload
                .as_ref()
                .map_or(0, |upload| upload.id.len() + 64)
            + submission
                .comment
                .as_ref()
                .map_or(0, |comment| comment.id.len() + 128)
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
            entry.in_flight = true;
            return Ok(entry.submission.clone());
        }
        let submission = CommentSubmission::new(input, attachment_path.map(Into::into));
        let bytes = Self::estimate_bytes(&submission);
        if bytes > self.max_bytes
            || self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(bytes) > self.max_bytes
        {
            self.make_room(bytes, now);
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
                in_flight: true,
            },
        );
        Ok(submission)
    }

    /// Retain updated submission progress after a failed/queued attempt.
    pub fn store_failure(&mut self, key: String, submission: CommentSubmission) {
        let bytes = Self::estimate_bytes(&submission);
        if let Some(entry) = self.entries.get_mut(&key) {
            self.bytes = self.bytes.saturating_sub(entry.bytes);
            entry.submission = submission;
            entry.bytes = bytes;
            entry.in_flight = false;
            self.bytes = self.bytes.saturating_add(bytes);
        } else if bytes <= self.max_bytes && self.entries.len() < self.max_entries {
            self.bytes = self.bytes.saturating_add(bytes);
            self.entries.insert(
                key,
                RegisteredSubmission {
                    submission,
                    bytes,
                    inserted_at: Instant::now(),
                    in_flight: false,
                },
            );
        }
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
        self.entries.get(key).is_some_and(|entry| !entry.in_flight)
    }

    fn make_room(&mut self, needed: usize, now: Instant) {
        while self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(needed) > self.max_bytes
        {
            if !self.evict_oldest() {
                break;
            }
        }
        let _ = now;
    }

    fn evict_oldest(&mut self) -> bool {
        let oldest = self
            .entries
            .iter()
            .filter(|(_, entry)| !entry.in_flight)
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
                !entry.in_flight && now.duration_since(entry.inserted_at) >= retention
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
                .filter(|entry| entry.in_flight)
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
    match error {
        ClientError::Api(api) => {
            (400..500).contains(&api.status) && !matches!(api.status, 408 | 409 | 425 | 429)
        }
        ClientError::NotFound(_) => true,
        _ => false,
    }
}
