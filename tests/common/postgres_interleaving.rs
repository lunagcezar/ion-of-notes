//! Shared deterministic PostgreSQL interleaving fixtures for integration tests.
//!
//! These helpers hold row/table locks from an independent connection and wait
//! on `pg_stat_activity` so tests observe real lock contention without fixed
//! timing assumptions.

#![allow(dead_code)]

use std::time::{Duration, Instant};

/// An independent PostgreSQL connection holding a transaction-level lock.
///
/// `statement` should acquire a row/table lock (for example
/// `SELECT 1 FROM workspace_meta WHERE id = 1 FOR UPDATE`). The transaction is
/// opened by this helper and always rolled back on drop.
pub struct DatabaseRowLock {
    client: postgres::Client,
    released: bool,
}

impl DatabaseRowLock {
    pub fn hold(url: &str, statement: &str) -> Self {
        let mut client =
            postgres::Client::connect(url, postgres::NoTls).expect("postgres lock connection");
        let sql = format!("BEGIN; {statement}");
        client
            .batch_execute(&sql)
            .unwrap_or_else(|error| panic!("acquire database lock `{statement}`: {error}"));
        Self {
            client,
            released: false,
        }
    }

    pub fn release(mut self) {
        if !self.released {
            let _ = self.client.batch_execute("ROLLBACK");
            self.released = true;
        }
    }
}

impl Drop for DatabaseRowLock {
    fn drop(&mut self) {
        if !self.released {
            let _ = self.client.batch_execute("ROLLBACK");
            self.released = true;
        }
    }
}

/// Wait until at least `min_waiting` sessions wait on a lock with a query
/// containing `query_fragment`. Returns the observed count and panics on
/// timeout so callers cannot accidentally pass through a missed interleaving.
pub fn wait_for_blocked_sessions(
    url: &str,
    min_waiting: i64,
    query_fragment: &str,
    timeout: Duration,
) -> i64 {
    let mut monitor =
        postgres::Client::connect(url, postgres::NoTls).expect("postgres monitor connection");
    let deadline = Instant::now() + timeout;
    loop {
        let waiting: i64 = monitor
            .query_one(
                "SELECT COUNT(*) FROM pg_stat_activity
                 WHERE datname = current_database()
                   AND wait_event_type = 'Lock'
                   AND query LIKE '%' || $1 || '%'",
                &[&query_fragment],
            )
            .expect("read pg_stat_activity")
            .get::<_, i64>(0);
        if waiting >= min_waiting {
            return waiting;
        }
        assert!(
            Instant::now() < deadline,
            "expected {min_waiting} blocked session(s) matching {query_fragment:?}, observed {waiting}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
