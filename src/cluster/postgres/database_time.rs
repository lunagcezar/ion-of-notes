//! Authoritative PostgreSQL time helpers and deadline-bounded clock reads.

use postgres::{Client, Error, Transaction};
use std::io;
use std::time::{Duration, Instant};

/// Convert a saturating unsigned value into PostgreSQL BIGINT space.
pub(super) fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Convert a PostgreSQL BIGINT into unsigned space (negative -> zero).
pub(super) fn from_i64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

pub(crate) fn db_now_ms<C: postgres::GenericClient>(client: &mut C) -> io::Result<u64> {
    let row = client
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .map_err(io::Error::other)?;
    Ok(from_i64(row.get(0)))
}

pub(super) fn deadline_error(operation: &str) -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, format!("{operation} timed out"))
}

fn is_deadline_pg_error(error: &Error) -> bool {
    matches!(
        error.code().map(|code| code.code()),
        Some("55P03" | "57014")
    )
}

pub(super) fn map_deadline_error(error: Error, operation: &str) -> io::Error {
    if is_deadline_pg_error(&error) {
        deadline_error(operation)
    } else {
        io::Error::other(error)
    }
}

/// Apply the caller's remaining monotonic budget as transaction-local lock
/// and statement timeouts.
pub(super) fn apply_transaction_deadline(
    transaction: &mut Transaction<'_>,
    deadline: Instant,
    operation: &str,
) -> io::Result<()> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(deadline_error(operation));
    }
    let millis = remaining.as_millis().max(1).min(i64::MAX as u128) as i64;
    transaction
        .batch_execute(&format!(
            "SET LOCAL lock_timeout = {millis}; SET LOCAL statement_timeout = {millis};"
        ))
        .map_err(|error| map_deadline_error(error, operation))
}

/// Read authoritative database time after commit while counting the read,
/// any simulated response delay and transaction commit inside the caller's
/// deadline (spec 531).
pub(super) fn db_now_ms_bounded(
    client: &mut Client,
    deadline: Instant,
    operation: &str,
    response_delay: Duration,
) -> io::Result<u64> {
    if !response_delay.is_zero() {
        std::thread::sleep(response_delay);
    }
    if Instant::now() >= deadline {
        return Err(deadline_error(operation));
    }
    let mut transaction = client
        .transaction()
        .map_err(|error| map_deadline_error(error, operation))?;
    if Instant::now() >= deadline {
        return Err(deadline_error(operation));
    }
    apply_transaction_deadline(&mut transaction, deadline, operation)?;
    if Instant::now() >= deadline {
        return Err(deadline_error(operation));
    }
    let row = transaction
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .map_err(|error| map_deadline_error(error, operation))?;
    let now = from_i64(row.get(0));
    if Instant::now() >= deadline {
        return Err(deadline_error(operation));
    }
    transaction
        .commit()
        .map_err(|error| map_deadline_error(error, operation))?;
    if Instant::now() >= deadline {
        return Err(deadline_error(operation));
    }
    Ok(now)
}
