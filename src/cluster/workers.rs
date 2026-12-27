//! Persistent background-worker ownership with expiring leases (spec-405).

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobLease {
    pub job_id: String,
    pub owner: String,
    pub generation: u64,
    /// Monotonic identity of the exact ownership operation within a generation.
    /// Successive renewals advance it so delayed cleanup/release cannot affect
    /// a newer successful renewal (spec 539 / R17-01).
    pub renewal_revision: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug)]
struct JobState {
    owner: String,
    generation: u64,
    renewal_revision: u64,
    expires_at_ms: u64,
}

/// Claims expiring ownership for background jobs across nodes.
pub trait WorkerCoordinator: Send + Sync {
    fn claim(
        &self,
        job_id: &str,
        owner: &str,
        now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<JobLease>>;
    fn renew(&self, lease: &JobLease, now_ms: u64, ttl_ms: u64) -> io::Result<Option<JobLease>>;
    fn release(&self, lease: &JobLease) -> io::Result<()>;
    fn owner(&self, job_id: &str, now_ms: u64) -> io::Result<Option<String>>;

    /// Claim with an explicit operation deadline (spec 531). Adapters that do
    /// not support deadline-bounded validation delegate to `claim`.
    fn claim_with_timeout(
        &self,
        job_id: &str,
        owner: &str,
        now_ms: u64,
        ttl_ms: u64,
        timeout: Duration,
    ) -> io::Result<Option<JobLease>> {
        let _ = timeout;
        self.claim(job_id, owner, now_ms, ttl_ms)
    }

    /// Renew with an explicit operation deadline (spec 531).
    fn renew_with_timeout(
        &self,
        lease: &JobLease,
        now_ms: u64,
        ttl_ms: u64,
        timeout: Duration,
    ) -> io::Result<Option<JobLease>> {
        let _ = timeout;
        self.renew(lease, now_ms, ttl_ms)
    }
}

#[derive(Clone, Default)]
pub struct InMemoryWorkerCoordinator {
    jobs: Arc<Mutex<BTreeMap<String, JobState>>>,
    generations: Arc<Mutex<u64>>,
}

impl InMemoryWorkerCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_generation(&self) -> io::Result<u64> {
        let mut generation = self
            .generations
            .lock()
            .map_err(|_| io::Error::other("worker coordinator poisoned"))?;
        *generation = generation.saturating_add(1);
        Ok(*generation)
    }
}

impl WorkerCoordinator for InMemoryWorkerCoordinator {
    fn claim(
        &self,
        job_id: &str,
        owner: &str,
        now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<JobLease>> {
        if owner.trim().is_empty() || ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires an owner and positive ttl",
            ));
        }
        let mut jobs = self
            .jobs
            .lock()
            .map_err(|_| io::Error::other("worker coordinator poisoned"))?;
        if let Some(existing) = jobs.get(job_id)
            && existing.owner != owner
            && existing.expires_at_ms > now_ms
        {
            return Ok(None);
        }
        let generation = self.next_generation()?;
        let expires_at_ms = now_ms.saturating_add(ttl_ms);
        jobs.insert(
            job_id.to_string(),
            JobState {
                owner: owner.to_string(),
                generation,
                renewal_revision: 0,
                expires_at_ms,
            },
        );
        Ok(Some(JobLease {
            job_id: job_id.to_string(),
            owner: owner.to_string(),
            generation,
            renewal_revision: 0,
            expires_at_ms,
        }))
    }

    fn renew(&self, lease: &JobLease, now_ms: u64, ttl_ms: u64) -> io::Result<Option<JobLease>> {
        if ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires a positive ttl",
            ));
        }
        let mut jobs = self
            .jobs
            .lock()
            .map_err(|_| io::Error::other("worker coordinator poisoned"))?;
        let Some(current) = jobs.get_mut(&lease.job_id) else {
            return Ok(None);
        };
        if current.owner != lease.owner
            || current.generation != lease.generation
            || current.expires_at_ms <= now_ms
        {
            return Ok(None);
        }
        current.expires_at_ms = now_ms.saturating_add(ttl_ms);
        current.renewal_revision = current.renewal_revision.saturating_add(1);
        Ok(Some(JobLease {
            renewal_revision: current.renewal_revision,
            expires_at_ms: current.expires_at_ms,
            ..lease.clone()
        }))
    }

    fn release(&self, lease: &JobLease) -> io::Result<()> {
        let mut jobs = self
            .jobs
            .lock()
            .map_err(|_| io::Error::other("worker coordinator poisoned"))?;
        if jobs.get(&lease.job_id).is_some_and(|current| {
            current.owner == lease.owner
                && current.generation == lease.generation
                && current.renewal_revision == lease.renewal_revision
        }) {
            jobs.remove(&lease.job_id);
        }
        Ok(())
    }

    fn owner(&self, job_id: &str, now_ms: u64) -> io::Result<Option<String>> {
        Ok(self
            .jobs
            .lock()
            .map_err(|_| io::Error::other("worker coordinator poisoned"))?
            .get(job_id)
            .filter(|state| state.expires_at_ms > now_ms)
            .map(|state| state.owner.clone()))
    }
}
