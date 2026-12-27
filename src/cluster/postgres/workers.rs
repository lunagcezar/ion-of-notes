//! Generation-fenced PostgreSQL worker leases.

use super::PostgresSharedAdapters;
use super::database_time::{
    apply_transaction_deadline, db_now_ms, db_now_ms_bounded, deadline_error, from_i64,
    map_deadline_error, to_i64,
};
use super::ownership::validate_returned_ownership;
use crate::cluster::workers::{JobLease, WorkerCoordinator};
use postgres::Client;
use std::io;
use std::time::{Duration, Instant};

const WORKER_OPERATION_TIMEOUT: Duration = Duration::from_secs(5);
const CLAIM_OPERATION: &str = "worker claim";
const RENEW_OPERATION: &str = "worker renewal";

fn clear_delayed_claim(client: &mut Client, lease: &JobLease) -> io::Result<()> {
    client
        .execute(
            "UPDATE cluster_worker_leases
             SET owner = '', expires_at_ms = 0
             WHERE job_id = $1 AND owner = $2 AND generation = $3
               AND renewal_revision = $4",
            &[
                &lease.job_id,
                &lease.owner,
                &to_i64(lease.generation),
                &to_i64(lease.renewal_revision),
            ],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

impl PostgresSharedAdapters {
    fn claim_inner(
        &self,
        job_id: &str,
        owner: &str,
        _now_ms: u64,
        ttl_ms: u64,
        timeout: Duration,
    ) -> io::Result<Option<JobLease>> {
        if owner.trim().is_empty() || ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires an owner and positive ttl",
            ));
        }
        let deadline = Instant::now() + timeout;
        let mut client = self.pool.checkout_before(deadline)?;
        let mut transaction = client
            .transaction()
            .map_err(|error| map_deadline_error(error, CLAIM_OPERATION))?;
        apply_transaction_deadline(&mut transaction, deadline, CLAIM_OPERATION)?;
        transaction
            .query_one("SELECT pg_advisory_xact_lock(1, hashtext($1))", &[&job_id])
            .map_err(|error| map_deadline_error(error, CLAIM_OPERATION))?;
        let existing = transaction
            .query_opt(
                "SELECT owner, generation, expires_at_ms
                 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
                &[&job_id],
            )
            .map_err(|error| map_deadline_error(error, CLAIM_OPERATION))?;
        // Evaluate expiry after obtaining the ownership row lock so a wait on
        // another transaction cannot revive an expired generation (spec 489).
        let now_ms = db_now_ms(&mut transaction)?;
        let lease = match existing {
            None => {
                // Expiry is calculated by the INSERT at execution time so a
                // table/row wait cannot return already-expired ownership
                // (spec 506 / R15-02).
                let inserted = transaction
                    .query_one(
                        "INSERT INTO cluster_worker_leases
                            (job_id, owner, generation, renewal_revision, expires_at_ms)
                         VALUES ($1, $2, 1, 0,
                            (extract(epoch FROM clock_timestamp()) * 1000)::bigint + $3)
                         RETURNING expires_at_ms",
                        &[&job_id, &owner, &to_i64(ttl_ms)],
                    )
                    .map_err(|error| map_deadline_error(error, CLAIM_OPERATION))?;
                Some(JobLease {
                    job_id: job_id.to_string(),
                    owner: owner.to_string(),
                    generation: 1,
                    renewal_revision: 0,
                    expires_at_ms: from_i64(inserted.get(0)),
                })
            }
            Some(row) => {
                let current_owner: String = row.get(0);
                let generation = from_i64(row.get::<_, i64>(1));
                let current_expires = from_i64(row.get::<_, i64>(2));
                if current_owner == owner
                    || current_owner.is_empty()
                    || !super::ownership::LeaseWindow::from_expiry(current_expires)
                        .is_active_at(now_ms)
                {
                    let generation = generation.saturating_add(1);
                    let updated = transaction
                        .query_one(
                            "UPDATE cluster_worker_leases
                             SET owner = $2, generation = $3, renewal_revision = 0,
                                 expires_at_ms =
                                    (extract(epoch FROM clock_timestamp()) * 1000)::bigint + $4
                             WHERE job_id = $1
                             RETURNING expires_at_ms",
                            &[&job_id, &owner, &to_i64(generation), &to_i64(ttl_ms)],
                        )
                        .map_err(|error| map_deadline_error(error, CLAIM_OPERATION))?;
                    Some(JobLease {
                        job_id: job_id.to_string(),
                        owner: owner.to_string(),
                        generation,
                        renewal_revision: 0,
                        expires_at_ms: from_i64(updated.get(0)),
                    })
                } else {
                    None
                }
            }
        };
        if Instant::now() >= deadline {
            drop(transaction);
            return Err(deadline_error(CLAIM_OPERATION));
        }
        transaction
            .commit()
            .map_err(|error| map_deadline_error(error, CLAIM_OPERATION))?;
        if Instant::now() >= deadline {
            if let Some(lease) = &lease {
                let _ = clear_delayed_claim(&mut client, lease);
            }
            return Err(deadline_error(CLAIM_OPERATION));
        }
        if let Some(lease) = &lease {
            let delay = self.take_post_commit_validation_delay();
            let after_commit_ms =
                match db_now_ms_bounded(&mut client, deadline, CLAIM_OPERATION, delay) {
                    Ok(now) => now,
                    Err(error) => {
                        let _ = clear_delayed_claim(&mut client, lease);
                        return Err(error);
                    }
                };
            if Instant::now() >= deadline {
                let _ = clear_delayed_claim(&mut client, lease);
                return Err(deadline_error(CLAIM_OPERATION));
            }
            if !validate_returned_ownership(lease.expires_at_ms, after_commit_ms) {
                clear_delayed_claim(&mut client, lease)?;
                return Ok(None);
            }
        }
        Ok(lease)
    }

    fn renew_inner(
        &self,
        lease: &JobLease,
        _now_ms: u64,
        ttl_ms: u64,
        timeout: Duration,
    ) -> io::Result<Option<JobLease>> {
        if ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires a positive ttl",
            ));
        }
        let deadline = Instant::now() + timeout;
        let mut client = self.pool.checkout_before(deadline)?;
        let mut transaction = client
            .transaction()
            .map_err(|error| map_deadline_error(error, RENEW_OPERATION))?;
        apply_transaction_deadline(&mut transaction, deadline, RENEW_OPERATION)?;
        let existing = transaction
            .query_opt(
                "SELECT owner, generation, expires_at_ms
                 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
                &[&lease.job_id],
            )
            .map_err(|error| map_deadline_error(error, RENEW_OPERATION))?;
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
                    && super::ownership::LeaseWindow::from_expiry(expires_at_ms).is_active_at(now)
                {
                    // The UPDATE can itself block after row-lock validation.
                    // Re-check expiry and calculate the new deadline at
                    // execution time (spec 506 / R15-02).
                    transaction
                        .query_opt(
                            "UPDATE cluster_worker_leases
                             SET expires_at_ms =
                                    (extract(epoch FROM clock_timestamp()) * 1000)::bigint + $2,
                                 renewal_revision = renewal_revision + 1
                             WHERE job_id = $1 AND owner = $3 AND generation = $4
                               AND owner <> ''
                               AND expires_at_ms >
                                   (extract(epoch FROM clock_timestamp()) * 1000)::bigint
                             RETURNING expires_at_ms, renewal_revision",
                            &[
                                &lease.job_id,
                                &to_i64(ttl_ms),
                                &lease.owner,
                                &to_i64(lease.generation),
                            ],
                        )
                        .map_err(|error| map_deadline_error(error, RENEW_OPERATION))?
                        .map(|row| JobLease {
                            expires_at_ms: from_i64(row.get(0)),
                            renewal_revision: from_i64(row.get(1)),
                            ..lease.clone()
                        })
                } else {
                    None
                }
            }
            None => None,
        };
        if Instant::now() >= deadline {
            drop(transaction);
            return Err(deadline_error(RENEW_OPERATION));
        }
        transaction
            .commit()
            .map_err(|error| map_deadline_error(error, RENEW_OPERATION))?;
        if Instant::now() >= deadline {
            if let Some(renewed) = &renewed {
                let _ = clear_delayed_claim(&mut client, renewed);
            }
            return Err(deadline_error(RENEW_OPERATION));
        }
        if let Some(renewed) = &renewed {
            let delay = self.take_post_commit_validation_delay();
            let after_commit_ms =
                match db_now_ms_bounded(&mut client, deadline, RENEW_OPERATION, delay) {
                    Ok(now) => now,
                    Err(error) => {
                        let _ = clear_delayed_claim(&mut client, renewed);
                        return Err(error);
                    }
                };
            if Instant::now() >= deadline {
                let _ = clear_delayed_claim(&mut client, renewed);
                return Err(deadline_error(RENEW_OPERATION));
            }
            if !validate_returned_ownership(renewed.expires_at_ms, after_commit_ms) {
                clear_delayed_claim(&mut client, renewed)?;
                return Ok(None);
            }
        }
        Ok(renewed)
    }
}

impl WorkerCoordinator for PostgresSharedAdapters {
    fn claim(
        &self,
        job_id: &str,
        owner: &str,
        now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<JobLease>> {
        self.claim_inner(job_id, owner, now_ms, ttl_ms, WORKER_OPERATION_TIMEOUT)
    }

    fn claim_with_timeout(
        &self,
        job_id: &str,
        owner: &str,
        now_ms: u64,
        ttl_ms: u64,
        timeout: Duration,
    ) -> io::Result<Option<JobLease>> {
        self.claim_inner(job_id, owner, now_ms, ttl_ms, timeout)
    }

    fn renew(&self, lease: &JobLease, now_ms: u64, ttl_ms: u64) -> io::Result<Option<JobLease>> {
        self.renew_inner(lease, now_ms, ttl_ms, WORKER_OPERATION_TIMEOUT)
    }

    fn renew_with_timeout(
        &self,
        lease: &JobLease,
        now_ms: u64,
        ttl_ms: u64,
        timeout: Duration,
    ) -> io::Result<Option<JobLease>> {
        self.renew_inner(lease, now_ms, ttl_ms, timeout)
    }

    fn release(&self, lease: &JobLease) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "UPDATE cluster_worker_leases
                 SET owner = '', expires_at_ms = 0
                 WHERE job_id = $1 AND owner = $2 AND generation = $3
                   AND renewal_revision = $4",
                &[
                    &lease.job_id,
                    &lease.owner,
                    &to_i64(lease.generation),
                    &to_i64(lease.renewal_revision),
                ],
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
