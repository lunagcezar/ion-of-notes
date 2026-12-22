//! Generation-fenced PostgreSQL worker leases.

use super::PostgresSharedAdapters;
use super::database_time::{db_now_ms, from_i64, to_i64};
use crate::cluster::workers::{JobLease, WorkerCoordinator};
use std::io;

impl WorkerCoordinator for PostgresSharedAdapters {
    fn claim(
        &self,
        job_id: &str,
        owner: &str,
        _now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<JobLease>> {
        if owner.trim().is_empty() || ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires an owner and positive ttl",
            ));
        }
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        transaction
            .query_one("SELECT pg_advisory_xact_lock(1, hashtext($1))", &[&job_id])
            .map_err(io::Error::other)?;
        let existing = transaction
            .query_opt(
                "SELECT owner, generation, expires_at_ms
                 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
                &[&job_id],
            )
            .map_err(io::Error::other)?;
        // Evaluate expiry after obtaining the ownership row lock so a wait on
        // another transaction cannot revive an expired generation (spec 489).
        let now_ms = db_now_ms(&mut transaction)?;
        let expires_at_ms = now_ms.saturating_add(ttl_ms);
        let lease = match existing {
            None => {
                transaction
                    .execute(
                        "INSERT INTO cluster_worker_leases
                            (job_id, owner, generation, expires_at_ms)
                         VALUES ($1, $2, 1, $3)",
                        &[&job_id, &owner, &to_i64(expires_at_ms)],
                    )
                    .map_err(io::Error::other)?;
                Some(JobLease {
                    job_id: job_id.to_string(),
                    owner: owner.to_string(),
                    generation: 1,
                    expires_at_ms,
                })
            }
            Some(row) => {
                let current_owner: String = row.get(0);
                let generation = from_i64(row.get::<_, i64>(1));
                let current_expires = from_i64(row.get::<_, i64>(2));
                if current_owner == owner || current_owner.is_empty() || current_expires <= now_ms {
                    let generation = generation.saturating_add(1);
                    transaction
                        .execute(
                            "UPDATE cluster_worker_leases
                             SET owner = $2, generation = $3, expires_at_ms = $4
                             WHERE job_id = $1",
                            &[&job_id, &owner, &to_i64(generation), &to_i64(expires_at_ms)],
                        )
                        .map_err(io::Error::other)?;
                    Some(JobLease {
                        job_id: job_id.to_string(),
                        owner: owner.to_string(),
                        generation,
                        expires_at_ms,
                    })
                } else {
                    None
                }
            }
        };
        transaction.commit().map_err(io::Error::other)?;
        Ok(lease)
    }

    fn renew(&self, lease: &JobLease, _now_ms: u64, ttl_ms: u64) -> io::Result<Option<JobLease>> {
        if ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires a positive ttl",
            ));
        }
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        let existing = transaction
            .query_opt(
                "SELECT owner, generation, expires_at_ms
                 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
                &[&lease.job_id],
            )
            .map_err(io::Error::other)?;
        // Fresh database time after waiting for the row lock rejects a renewal
        // whose ownership period expired while blocked (spec 489).
        let now = db_now_ms(&mut transaction)?;
        let renewed = match existing {
            Some(row) => {
                let owner: String = row.get(0);
                let generation = from_i64(row.get::<_, i64>(1));
                let expires_at_ms = from_i64(row.get::<_, i64>(2));
                if !owner.is_empty()
                    && owner == lease.owner
                    && generation == lease.generation
                    && expires_at_ms > now
                {
                    let expires_at_ms = now.saturating_add(ttl_ms);
                    transaction
                        .execute(
                            "UPDATE cluster_worker_leases
                             SET expires_at_ms = $2
                             WHERE job_id = $1 AND owner = $3 AND generation = $4",
                            &[
                                &lease.job_id,
                                &to_i64(expires_at_ms),
                                &lease.owner,
                                &to_i64(lease.generation),
                            ],
                        )
                        .map_err(io::Error::other)?;
                    Some(JobLease {
                        expires_at_ms,
                        ..lease.clone()
                    })
                } else {
                    None
                }
            }
            None => None,
        };
        transaction.commit().map_err(io::Error::other)?;
        Ok(renewed)
    }

    fn release(&self, lease: &JobLease) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "UPDATE cluster_worker_leases
                 SET owner = '', expires_at_ms = 0
                 WHERE job_id = $1 AND owner = $2 AND generation = $3",
                &[&lease.job_id, &lease.owner, &to_i64(lease.generation)],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn owner(&self, job_id: &str, _now_ms: u64) -> io::Result<Option<String>> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT owner FROM cluster_worker_leases
                 WHERE job_id = $1 AND owner <> ''
                   AND expires_at_ms > (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
                &[&job_id],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| row.get(0)))
    }
}
