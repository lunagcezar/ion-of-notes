//! Bounded pending client mutation identities (spec 0739).
//!
//! The store keeps only a SHA-256 fingerprint and the idempotency key for
//! uncertain intents. Full request bodies are never retained. Capacity is
//! explicit and fails closed instead of evicting an uncertain identity, which
//! would otherwise allow a duplicate operation.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::{ClientError, new_idempotency_key};

pub const DEFAULT_PENDING_MUTATION_ENTRIES: usize = 4096;
pub const DEFAULT_PENDING_MUTATION_BYTES: usize = 1024 * 1024;
pub const DEFAULT_PENDING_MUTATION_RETENTION_SECS: u64 = 24 * 60 * 60;
const ENTRY_OVERHEAD_BYTES: usize = 128;

/// Observable bounds and activity of the pending client mutation store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PendingMutationStats {
    pub entries: usize,
    pub bytes: usize,
    pub max_entries: usize,
    pub max_bytes: usize,
    pub retention_secs: u64,
    pub oldest_age_secs: u64,
    pub expired: u64,
    pub completed: u64,
    pub superseded: u64,
    pub capacity_rejections: u64,
}

struct PendingEntry {
    key: String,
    path: String,
    inserted_at: Instant,
    bytes: usize,
}

pub(crate) struct PendingMutations {
    entries: BTreeMap<[u8; 32], PendingEntry>,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
    retention: Duration,
    expired: u64,
    completed: u64,
    superseded: u64,
    capacity_rejections: u64,
}

impl PendingMutations {
    pub(crate) fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            bytes: 0,
            max_entries: DEFAULT_PENDING_MUTATION_ENTRIES,
            max_bytes: DEFAULT_PENDING_MUTATION_BYTES,
            retention: Duration::from_secs(DEFAULT_PENDING_MUTATION_RETENTION_SECS),
            expired: 0,
            completed: 0,
            superseded: 0,
            capacity_rejections: 0,
        }
    }

    pub(crate) fn configure(&mut self, max_entries: usize, max_bytes: usize, retention: Duration) {
        self.max_entries = max_entries.max(1);
        self.max_bytes = max_bytes.max(1);
        self.retention = retention;
        self.purge_expired(Instant::now());
    }

    pub(crate) fn key_for(
        &mut self,
        fingerprint: [u8; 32],
        path: &str,
        now: Instant,
    ) -> Result<String, ClientError> {
        self.purge_expired(now);
        if let Some(entry) = self.entries.get(&fingerprint) {
            return Ok(entry.key.clone());
        }
        let path = path.split('?').next().unwrap_or(path).to_string();
        let key = new_idempotency_key();
        let bytes = ENTRY_OVERHEAD_BYTES + fingerprint.len() + key.len() + path.len();
        if self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(bytes) > self.max_bytes
        {
            self.capacity_rejections = self.capacity_rejections.saturating_add(1);
            return Err(ClientError::PendingLimit {
                entries: self.entries.len(),
                max_entries: self.max_entries,
                bytes: self.bytes,
                max_bytes: self.max_bytes,
            });
        }
        self.entries.insert(
            fingerprint,
            PendingEntry {
                key: key.clone(),
                path,
                inserted_at: now,
                bytes,
            },
        );
        self.bytes = self.bytes.saturating_add(bytes);
        Ok(key)
    }

    pub(crate) fn remove(&mut self, fingerprint: &[u8; 32]) -> bool {
        let Some(entry) = self.entries.remove(fingerprint) else {
            return false;
        };
        self.bytes = self.bytes.saturating_sub(entry.bytes);
        self.completed = self.completed.saturating_add(1);
        true
    }

    /// Complete one intent and, for resource-scoped mutations, supersede any
    /// older uncertain intent against the same resource path (spec 0743).
    pub(crate) fn complete(
        &mut self,
        fingerprint: &[u8; 32],
        path: &str,
        invalidate_same_path: bool,
    ) {
        self.remove(fingerprint);
        if !invalidate_same_path {
            return;
        }
        let path = path.split('?').next().unwrap_or(path);
        let stale: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.path == path)
            .map(|(fingerprint, _)| *fingerprint)
            .collect();
        for fingerprint in stale {
            if let Some(entry) = self.entries.remove(&fingerprint) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                self.superseded = self.superseded.saturating_add(1);
            }
        }
    }

    fn purge_expired(&mut self, now: Instant) {
        let retention = self.retention;
        let expired: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| now.duration_since(entry.inserted_at) >= retention)
            .map(|(fingerprint, _)| *fingerprint)
            .collect();
        for fingerprint in expired {
            if let Some(entry) = self.entries.remove(&fingerprint) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                self.expired = self.expired.saturating_add(1);
            }
        }
    }

    pub(crate) fn stats(&mut self, now: Instant) -> PendingMutationStats {
        self.purge_expired(now);
        PendingMutationStats {
            entries: self.entries.len(),
            bytes: self.bytes,
            max_entries: self.max_entries,
            max_bytes: self.max_bytes,
            retention_secs: self.retention.as_secs(),
            oldest_age_secs: self
                .entries
                .values()
                .map(|entry| now.duration_since(entry.inserted_at).as_secs())
                .max()
                .unwrap_or(0),
            expired: self.expired,
            completed: self.completed,
            superseded: self.superseded,
            capacity_rejections: self.capacity_rejections,
        }
    }
}
