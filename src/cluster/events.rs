//! Cross-instance realtime event distribution with bounded resume (spec-404).

use crate::collab::Change;
use crate::server::realtime::Awareness;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

const DEFAULT_PUBLICATION_RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// One generation replacement update carried with a clustered REST change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtReseed {
    pub page_id: String,
    /// Base64 Yrs diff from the previous page document to the new generation,
    /// or the complete compact state when `reset` is true.
    pub update: String,
    /// True when the update is a compact checkpoint that replaces, rather than
    /// merges into, the previous document (spec 563).
    #[serde(default)]
    pub reset: bool,
    /// Checkpoint generation carried by a reset update.
    #[serde(default)]
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClusterEvent {
    Change {
        node_id: String,
        change: Change,
    },
    /// A REST mutation with the exact history-preserving CRDT replacement
    /// updates computed from the originating node's existing documents.
    ChangeWithReseed {
        node_id: String,
        change: Change,
        reseeds: Vec<CrdtReseed>,
    },
    Awareness {
        node_id: String,
        awareness: Awareness,
    },
    CrdtUpdate {
        node_id: String,
        page_id: String,
        update: String,
    },
    PresenceLeft {
        node_id: String,
        session_id: String,
    },
    AccessChanged {
        node_id: String,
        reason: String,
    },
    AuthChanged {
        node_id: String,
        member_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub seq: u64,
    pub workspace_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication_id: Option<String>,
    pub event: ClusterEvent,
}

/// Message delivered to a cluster subscription. A retained-history gap is an
/// explicit discontinuity rather than silently skipped events.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClusterSubscriptionEvent {
    Event(EventEnvelope),
    ResetRequired { latest_seq: u64 },
}

/// An event committed with its originating document mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterPublication {
    pub id: String,
    pub event: ClusterEvent,
}

impl ClusterPublication {
    pub(crate) fn from_storage(id: String, json: &str) -> io::Result<Self> {
        let event = serde_json::from_str(json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(Self { id, event })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPage {
    pub events: Vec<EventEnvelope>,
    pub earliest_seq: u64,
    pub latest_seq: u64,
    pub reset_required: bool,
}

/// Result of applying one bounded page of the shared event log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClusterEventProgress {
    /// Applied through the sequence observed when reading the page.
    Current { applied: u64 },
    /// More events remain through the observed sequence.
    Behind { applied: u64, target: u64 },
    /// Rebuilt the projection after a gap in retained events.
    Resynced { applied: u64 },
    /// The applied cursor is ahead of the authoritative target sequence,
    /// indicating restored or replaced event history that requires a reset.
    Ahead { applied: u64, target: u64 },
}

/// Shared event log for change/awareness/auth notifications across nodes.
pub trait ClusterEventBus: Send + Sync {
    fn publish(&self, workspace_id: &str, event: ClusterEvent) -> io::Result<u64>;
    /// Repeated publication of a retained identity returns its original sequence.
    fn publish_record(&self, workspace_id: &str, record: &ClusterPublication) -> io::Result<u64>;
    fn resume(&self, workspace_id: &str, since: u64, limit: usize) -> io::Result<EventPage>;
    fn latest_seq(&self, workspace_id: &str) -> io::Result<u64>;
    fn subscribe(
        &self,
        workspace_id: &str,
    ) -> io::Result<broadcast::Receiver<ClusterSubscriptionEvent>>;
}

struct WorkspaceLog {
    next_seq: u64,
    earliest_seq: u64,
    log: VecDeque<EventEnvelope>,
    publications: BTreeMap<String, (u64, Instant)>,
    senders: Vec<broadcast::Sender<ClusterSubscriptionEvent>>,
}

impl WorkspaceLog {
    fn new() -> Self {
        Self {
            next_seq: 1,
            earliest_seq: 1,
            log: VecDeque::new(),
            publications: BTreeMap::new(),
            senders: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct InMemoryEventBus {
    capacity: usize,
    publication_retention: Duration,
    publication_identity_limit: usize,
    logs: Arc<Mutex<BTreeMap<String, WorkspaceLog>>>,
}

impl InMemoryEventBus {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            publication_retention: DEFAULT_PUBLICATION_RETENTION,
            publication_identity_limit: capacity.saturating_mul(16).max(1024),
            logs: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// Override how long in-memory publication identities remain retryable.
    pub fn with_publication_retention(mut self, retention: Duration) -> Self {
        self.publication_retention = retention;
        self
    }

    /// Bound the number of retained in-memory publication identities.
    pub fn with_publication_identity_limit(mut self, limit: usize) -> Self {
        self.publication_identity_limit = limit.max(1);
        self
    }

    fn prune_publications(&self, log: &mut WorkspaceLog) {
        let now = Instant::now();
        log.publications.retain(|_, (_, recorded)| {
            now.saturating_duration_since(*recorded) <= self.publication_retention
        });
        while log.publications.len() > self.publication_identity_limit {
            let Some(oldest) = log
                .publications
                .iter()
                .min_by_key(|(_, (seq, _))| *seq)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            log.publications.remove(&oldest);
        }
    }

    fn publish_envelope(
        &self,
        workspace_id: &str,
        event: ClusterEvent,
        publication_id: Option<String>,
    ) -> io::Result<u64> {
        let mut logs = self
            .logs
            .lock()
            .map_err(|_| io::Error::other("event bus poisoned"))?;
        let log = logs
            .entry(workspace_id.to_string())
            .or_insert_with(WorkspaceLog::new);
        self.prune_publications(log);
        if let Some(id) = &publication_id
            && let Some((seq, _)) = log.publications.get(id)
        {
            return Ok(*seq);
        }
        let seq = log.next_seq;
        log.next_seq = log.next_seq.saturating_add(1);
        if let Some(id) = &publication_id {
            log.publications.insert(id.clone(), (seq, Instant::now()));
            // Bound immediately after insertion so the limit is never exceeded
            // between publications.
            while log.publications.len() > self.publication_identity_limit {
                let Some(oldest) = log
                    .publications
                    .iter()
                    .min_by_key(|(_, (seq, _))| *seq)
                    .map(|(id, _)| id.clone())
                else {
                    break;
                };
                log.publications.remove(&oldest);
            }
        }
        let envelope = EventEnvelope {
            seq,
            workspace_id: workspace_id.to_string(),
            publication_id,
            event,
        };
        log.log.push_back(envelope.clone());
        log.senders.retain(|sender| sender.receiver_count() > 0);
        let message = ClusterSubscriptionEvent::Event(envelope.clone());
        for sender in &log.senders {
            let _ = sender.send(message.clone());
        }
        while log.log.len() > self.capacity {
            log.log.pop_front();
            log.earliest_seq = log.earliest_seq.saturating_add(1);
        }
        Ok(seq)
    }
}

impl Default for InMemoryEventBus {
    fn default() -> Self {
        Self::new(512)
    }
}

impl ClusterEventBus for InMemoryEventBus {
    fn publish(&self, workspace_id: &str, event: ClusterEvent) -> io::Result<u64> {
        self.publish_envelope(workspace_id, event, None)
    }

    fn publish_record(&self, workspace_id: &str, record: &ClusterPublication) -> io::Result<u64> {
        self.publish_envelope(workspace_id, record.event.clone(), Some(record.id.clone()))
    }

    fn resume(&self, workspace_id: &str, since: u64, limit: usize) -> io::Result<EventPage> {
        let logs = self
            .logs
            .lock()
            .map_err(|_| io::Error::other("event bus poisoned"))?;
        let Some(log) = logs.get(workspace_id) else {
            return Ok(EventPage {
                events: Vec::new(),
                earliest_seq: 1,
                latest_seq: 0,
                reset_required: since > 0,
            });
        };
        let latest_seq = log.next_seq.saturating_sub(1);
        let reset_required = since > latest_seq
            || (!log.log.is_empty() && since.saturating_add(1) < log.earliest_seq);
        let events: Vec<EventEnvelope> = if reset_required {
            Vec::new()
        } else {
            log.log
                .iter()
                .filter(|event| event.seq > since)
                .take(limit.max(1))
                .cloned()
                .collect()
        };
        Ok(EventPage {
            events,
            earliest_seq: log.earliest_seq,
            latest_seq,
            reset_required,
        })
    }

    fn latest_seq(&self, workspace_id: &str) -> io::Result<u64> {
        Ok(self
            .logs
            .lock()
            .map_err(|_| io::Error::other("event bus poisoned"))?
            .get(workspace_id)
            .map_or(0, |log| log.next_seq.saturating_sub(1)))
    }

    fn subscribe(
        &self,
        workspace_id: &str,
    ) -> io::Result<broadcast::Receiver<ClusterSubscriptionEvent>> {
        let mut logs = self
            .logs
            .lock()
            .map_err(|_| io::Error::other("event bus poisoned"))?;
        let log = logs
            .entry(workspace_id.to_string())
            .or_insert_with(WorkspaceLog::new);
        let (sender, receiver) = broadcast::channel(256);
        log.senders.push(sender);
        Ok(receiver)
    }
}
