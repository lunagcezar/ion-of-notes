//! Real-time change feed and presence hub (spec-040).
//!
//! This module is transport-neutral. The Axum WebSocket adapter consumes the
//! typed messages; tests can exercise the hub without a socket.

use crate::collab::Change;
use crate::lock::LockExt;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

/// Server-to-client WebSocket message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Ready {
        workspace_id: String,
        session_id: String,
        seq: u64,
        /// The client cursor is older than the retained log (spec-139).
        #[serde(default)]
        reset_required: bool,
    },
    /// The server dropped messages or cannot replay the cursor; the client must
    /// fetch a full snapshot and reconnect.
    Resync {
        reason: String,
    },
    Change {
        change: Change,
    },
    CommentCreated {
        page_id: String,
        actor: String,
        comment_id: String,
    },
    Presence {
        members: Vec<PresenceMember>,
    },
    CrdtSync {
        page_id: String,
        update: String,
        state_vector: String,
        #[serde(default)]
        generation: u64,
        #[serde(default)]
        reset_required: bool,
    },
    CrdtUpdate {
        page_id: String,
        update: String,
    },
    /// The server installed a compact checkpoint for one page; clients must
    /// discard their local document and apply the full snapshot update.
    CrdtReset {
        page_id: String,
        update: String,
        generation: u64,
    },
    Awareness {
        members: Vec<Awareness>,
    },
    /// Incremental update after the initial snapshot (spec-371).
    AwarenessDelta {
        updated: Vec<Awareness>,
        removed: Vec<String>,
    },
    Pong,
    Error {
        code: String,
        message: String,
    },
}

/// Client-to-server WebSocket message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Ping,
    CrdtSync {
        page_id: String,
        #[serde(default)]
        state_vector: Option<String>,
        #[serde(default)]
        generation: Option<u64>,
    },
    CrdtUpdate {
        page_id: String,
        update: String,
        #[serde(default)]
        generation: Option<u64>,
    },
    Awareness {
        awareness: Awareness,
    },
}

/// One active real-time participant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceMember {
    pub session_id: String,
    pub member_id: String,
    pub name: String,
    pub state: String,
}

/// One participant's cursor/selection awareness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Awareness {
    pub session_id: String,
    pub member_id: String,
    pub name: String,
    pub color: String,
    pub page_id: String,
    pub block_id: String,
    pub index: usize,
    #[serde(default)]
    pub selection_end: Option<usize>,
}

/// Broadcast hub shared by the server and every WebSocket session.
#[derive(Clone)]
pub struct RealtimeHub {
    sender: broadcast::Sender<ServerMessage>,
    presence: Arc<Mutex<BTreeMap<String, PresenceMember>>>,
    awareness: Arc<Mutex<BTreeMap<String, Awareness>>>,
}

impl RealtimeHub {
    pub(in crate::server) fn publish_comment(
        &self,
        page_id: String,
        actor: String,
        comment_id: String,
    ) {
        let _ = self.sender.send(ServerMessage::CommentCreated {
            page_id,
            actor,
            comment_id,
        });
    }
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self {
            sender,
            presence: Arc::new(Mutex::new(BTreeMap::new())),
            awareness: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ServerMessage> {
        self.sender.subscribe()
    }

    /// Publish one committed change to every subscriber.
    pub fn publish_change(&self, change: Change) {
        let _ = self.sender.send(ServerMessage::Change { change });
    }

    /// Publish one merged CRDT update.
    pub fn publish_crdt_update(&self, page_id: &str, update: &[u8]) {
        let _ = self.sender.send(ServerMessage::CrdtUpdate {
            page_id: page_id.to_string(),
            update: BASE64.encode(update),
        });
    }

    /// Publish a compact checkpoint replacement for one page (spec 563).
    pub fn publish_crdt_reset(&self, page_id: &str, update: &[u8], generation: u64) {
        let _ = self.sender.send(ServerMessage::CrdtReset {
            page_id: page_id.to_string(),
            update: BASE64.encode(update),
            generation,
        });
    }

    /// Tell every connected client that its cached state must be reloaded
    /// after a cluster event-log reset or shared-state reload.
    pub fn publish_resync(&self, reason: &str) {
        let _ = self.sender.send(ServerMessage::Resync {
            reason: reason.to_string(),
        });
    }

    /// Add a participant and broadcast the new presence list.
    pub fn join(&self, member: PresenceMember) {
        self.presence
            .lock_or_log()
            .insert(member.session_id.clone(), member);
        self.publish_presence();
    }

    /// Remove a participant and broadcast the new presence/awareness state.
    pub fn leave(&self, session_id: &str) {
        self.presence.lock_or_log().remove(session_id);
        let removed = self.awareness.lock_or_log().remove(session_id).is_some();
        self.publish_presence();
        if removed {
            let _ = self.sender.send(ServerMessage::AwarenessDelta {
                updated: Vec::new(),
                removed: vec![session_id.to_string()],
            });
        }
    }

    /// Store one participant's cursor/selection. New sessions get a full
    /// snapshot; subsequent cursor moves broadcast only that participant.
    pub fn update_awareness(&self, awareness: Awareness) {
        let mut map = self.awareness.lock_or_log();
        let existed = map
            .insert(awareness.session_id.clone(), awareness.clone())
            .is_some();
        let members = if existed {
            None
        } else {
            Some(map.values().cloned().collect::<Vec<_>>())
        };
        drop(map);
        match members {
            Some(members) => {
                let _ = self.sender.send(ServerMessage::Awareness { members });
            }
            None => {
                let _ = self.sender.send(ServerMessage::AwarenessDelta {
                    updated: vec![awareness],
                    removed: Vec::new(),
                });
            }
        }
    }

    /// Coalesce rapid awareness updates for a frame/tick: keep only the latest
    /// update per session and broadcast one delta (or a snapshot on new join).
    pub fn update_awareness_batch(&self, updates: Vec<Awareness>) {
        let mut latest: BTreeMap<String, Awareness> = BTreeMap::new();
        for update in updates {
            latest.insert(update.session_id.clone(), update);
        }
        if latest.is_empty() {
            return;
        }
        let mut map = self.awareness.lock_or_log();
        let mut new_sessions = Vec::new();
        let mut changed = Vec::new();
        for (session_id, awareness) in latest {
            if map.insert(session_id, awareness.clone()).is_none() {
                new_sessions.push(awareness.clone());
            }
            changed.push(awareness);
        }
        let full = if new_sessions.is_empty() {
            None
        } else {
            Some(map.values().cloned().collect::<Vec<_>>())
        };
        drop(map);
        match full {
            Some(members) => {
                let _ = self.sender.send(ServerMessage::Awareness { members });
            }
            None => {
                let _ = self.sender.send(ServerMessage::AwarenessDelta {
                    updated: changed,
                    removed: Vec::new(),
                });
            }
        }
    }

    /// Current cursor/selection awareness, ordered by session id.
    pub fn awareness(&self) -> Vec<Awareness> {
        self.awareness.lock_or_log().values().cloned().collect()
    }

    /// Current participants, ordered by session id.
    pub fn members(&self) -> Vec<PresenceMember> {
        self.presence.lock_or_log().values().cloned().collect()
    }

    fn publish_presence(&self) {
        let members = self.members();
        let _ = self.sender.send(ServerMessage::Presence { members });
    }
}
