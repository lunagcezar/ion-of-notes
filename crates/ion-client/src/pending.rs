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
    slots: Vec<String>,
    references: Vec<String>,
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
        slots: &[String],
        references: &[String],
        now: Instant,
    ) -> Result<String, ClientError> {
        self.purge_expired(now);
        if let Some(entry) = self.entries.get(&fingerprint) {
            return Ok(entry.key.clone());
        }
        let slots = slots.to_vec();
        let references = references.to_vec();
        let key = new_idempotency_key();
        let bytes = ENTRY_OVERHEAD_BYTES
            + fingerprint.len()
            + key.len()
            + slots.iter().map(String::len).sum::<usize>()
            + references.iter().map(String::len).sum::<usize>();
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
                slots,
                references,
                inserted_at: now,
                bytes,
            },
        );
        self.bytes = self.bytes.saturating_add(bytes);
        Ok(key)
    }

    pub(crate) fn slots_for(&self, fingerprint: &[u8; 32]) -> Option<Vec<String>> {
        self.entries
            .get(fingerprint)
            .map(|entry| entry.slots.clone())
    }

    pub(crate) fn has_reference(&self, reference: &str) -> bool {
        self.entries
            .values()
            .any(|entry| entry.references.iter().any(|item| item == reference))
    }

    /// Remove the entry for a fingerprint only when the request's effective
    /// idempotency key matches it (spec 0752).
    pub(crate) fn remove_matching(&mut self, fingerprint: &[u8; 32], key: &str) -> bool {
        if self
            .entries
            .get(fingerprint)
            .is_none_or(|entry| entry.key != key)
        {
            return false;
        }
        let Some(entry) = self.entries.remove(fingerprint) else {
            return false;
        };
        self.bytes = self.bytes.saturating_sub(entry.bytes);
        self.completed = self.completed.saturating_add(1);
        true
    }

    /// Reconcile an operation whose authoritative server status proves the
    /// stage completed, using the stored key/slots without requiring the
    /// original caller to supply them again (spec 0752).
    pub(crate) fn complete_existing(&mut self, fingerprint: &[u8; 32]) -> bool {
        let Some(entry) = self.entries.get(fingerprint) else {
            return false;
        };
        let key = entry.key.clone();
        let slots = entry.slots.clone();
        self.complete_with_slots(fingerprint, &key, &slots)
    }

    pub(crate) fn complete_with_slots(
        &mut self,
        fingerprint: &[u8; 32],
        key: &str,
        slots: &[String],
    ) -> bool {
        if self
            .entries
            .get(fingerprint)
            .is_none_or(|entry| entry.key != key)
        {
            return false;
        }
        let Some(entry) = self.entries.remove(fingerprint) else {
            return false;
        };
        self.bytes = self.bytes.saturating_sub(entry.bytes);
        self.completed = self.completed.saturating_add(1);
        if slots.is_empty() {
            return true;
        }
        let stale: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                !entry.slots.is_empty()
                    && entry
                        .slots
                        .iter()
                        .all(|slot| slots.iter().any(|completed| completed == slot))
            })
            .map(|(fingerprint, _)| *fingerprint)
            .collect();
        for fingerprint in stale {
            if let Some(entry) = self.entries.remove(&fingerprint) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                self.superseded = self.superseded.saturating_add(1);
            }
        }
        true
    }

    /// Supersede every pending intent whose slots are covered by a confirmed
    /// structural operation affecting a set of resources (spec 0800).
    pub(crate) fn complete_slots(&mut self, slots: &[String]) -> usize {
        if slots.is_empty() {
            return 0;
        }
        let stale: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                !entry.slots.is_empty()
                    && entry
                        .slots
                        .iter()
                        .all(|slot| slots.iter().any(|completed| completed == slot))
            })
            .map(|(fingerprint, _)| *fingerprint)
            .collect();
        let mut removed = 0;
        for fingerprint in stale {
            if let Some(entry) = self.entries.remove(&fingerprint) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                self.superseded = self.superseded.saturating_add(1);
                removed += 1;
            }
        }
        removed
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
