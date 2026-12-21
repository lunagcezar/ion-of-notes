//! Exclusive workspace leases and revision mirroring across server nodes.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Exclusive write lease for one workspace across nodes.
pub struct WorkspaceLease {
    release: Option<Box<dyn FnOnce() + Send>>,
    workspace_id: String,
    node_id: String,
    lease_token: String,
    revision: u64,
}

impl std::fmt::Debug for WorkspaceLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkspaceLease")
            .field("workspace_id", &self.workspace_id)
            .field("node_id", &self.node_id)
            .field("revision", &self.revision)
            .finish()
    }
}

impl WorkspaceLease {
    pub fn workspace_id(&self) -> &str {
        &self.workspace_id
    }

    #[cfg(feature = "postgres")]
    pub(crate) fn new(
        workspace_id: String,
        node_id: String,
        lease_token: String,
        revision: u64,
        release: impl FnOnce() + Send + 'static,
    ) -> Self {
        Self {
            release: Some(Box::new(release)),
            workspace_id,
            node_id,
            lease_token,
            revision,
        }
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn token(&self) -> &str {
        &self.lease_token
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl Drop for WorkspaceLease {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}

/// Serializes workspace writes and mirrors the durable revision record.
pub trait RevisionCoordinator: Send + Sync {
    fn acquire(
        &self,
        workspace_id: &str,
        node_id: &str,
        timeout: Duration,
    ) -> io::Result<WorkspaceLease>;
    fn revision(&self, workspace_id: &str) -> io::Result<u64>;
    fn commit(&self, workspace_id: &str, node_id: &str, revision: u64) -> io::Result<u64>;

    /// Commit the mirrored revision only while the exact lease token is still
    /// the active owner.
    fn commit_lease(&self, lease: &WorkspaceLease, revision: u64) -> io::Result<u64> {
        self.commit(lease.workspace_id(), lease.node_id(), revision)
    }
}

#[derive(Default)]
struct RevisionState {
    leases: HashMap<String, (String, String)>,
    revisions: HashMap<String, u64>,
}

#[derive(Clone, Default)]
pub struct InMemoryRevisionCoordinator {
    state: Arc<(Mutex<RevisionState>, Condvar)>,
}

impl InMemoryRevisionCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Current lease owner for observability/tests.
    pub fn lease_owner(&self, workspace_id: &str) -> Option<String> {
        self.state.0.lock().ok().and_then(|state| {
            state
                .leases
                .get(workspace_id)
                .map(|(owner, _)| owner.clone())
        })
    }
}

impl RevisionCoordinator for InMemoryRevisionCoordinator {
    fn acquire(
        &self,
        workspace_id: &str,
        node_id: &str,
        timeout: Duration,
    ) -> io::Result<WorkspaceLease> {
        if node_id.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "node id must not be empty",
            ));
        }
        let deadline = Instant::now() + timeout;
        let (lock, condition) = &*self.state;
        let mut state = lock
            .lock()
            .map_err(|_| io::Error::other("revision coordinator poisoned"))?;
        loop {
            match state.leases.get(workspace_id) {
                None => break,
                Some((owner, _)) if owner == node_id => {
                    return Err(io::Error::new(
                        io::ErrorKind::WouldBlock,
                        "node already holds this workspace lease",
                    ));
                }
                Some(_) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "workspace revision lease timed out",
                        ));
                    }
                    let (guard, _) = condition
                        .wait_timeout(state, deadline.saturating_duration_since(now))
                        .map_err(|_| io::Error::other("revision coordinator poisoned"))?;
                    state = guard;
                }
            }
        }
        let token = uuid::Uuid::new_v4().to_string();
        state.leases.insert(
            workspace_id.to_string(),
            (node_id.to_string(), token.clone()),
        );
        let revision = *state.revisions.get(workspace_id).unwrap_or(&0);
        let shared = Arc::clone(&self.state);
        let workspace = workspace_id.to_string();
        let owner = node_id.to_string();
        let release_token = token.clone();
        drop(state);
        Ok(WorkspaceLease {
            release: Some(Box::new(move || {
                if let Ok(mut state) = shared.0.lock()
                    && state.leases.get(&workspace) == Some(&(owner.clone(), release_token.clone()))
                {
                    state.leases.remove(&workspace);
                    shared.1.notify_all();
                }
            })),
            workspace_id: workspace_id.to_string(),
            node_id: node_id.to_string(),
            lease_token: token,
            revision,
        })
    }

    fn revision(&self, workspace_id: &str) -> io::Result<u64> {
        Ok(*self
            .state
            .0
            .lock()
            .map_err(|_| io::Error::other("revision coordinator poisoned"))?
            .revisions
            .get(workspace_id)
            .unwrap_or(&0))
    }

    fn commit(&self, workspace_id: &str, node_id: &str, revision: u64) -> io::Result<u64> {
        let mut state = self
            .state
            .0
            .lock()
            .map_err(|_| io::Error::other("revision coordinator poisoned"))?;
        if state
            .leases
            .get(workspace_id)
            .map(|(owner, _)| owner.as_str())
            != Some(node_id)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "workspace revision commit requires the active node lease",
            ));
        }
        commit_revision(&mut state.revisions, workspace_id, revision)
    }

    fn commit_lease(&self, lease: &WorkspaceLease, revision: u64) -> io::Result<u64> {
        let mut state = self
            .state
            .0
            .lock()
            .map_err(|_| io::Error::other("revision coordinator poisoned"))?;
        if state
            .leases
            .get(lease.workspace_id())
            .map(|(owner, token)| owner == lease.node_id() && token == lease.token())
            != Some(true)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "workspace revision commit requires the active lease token",
            ));
        }
        commit_revision(&mut state.revisions, lease.workspace_id(), revision)
    }
}

fn commit_revision(
    revisions: &mut HashMap<String, u64>,
    workspace_id: &str,
    revision: u64,
) -> io::Result<u64> {
    let current = *revisions.get(workspace_id).unwrap_or(&0);
    if revision < current {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("stale workspace revision {revision}; authoritative revision is {current}"),
        ));
    }
    if revision > current {
        revisions.insert(workspace_id.to_string(), revision);
    }
    Ok(revision)
}
