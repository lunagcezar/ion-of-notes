//! Authoritative PostgreSQL time helpers.

use std::io;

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
