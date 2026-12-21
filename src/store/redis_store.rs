//! Redis shared rate-limit adapter (spec-137).
//!
//! Enabled with `--features redis` and selected through `ION_OF_NOTES_REDIS_URL`.
//! The limiter uses one Redis counter per key and fixed window; INCR/EXPIRE run
//! in a small Lua script so the first hit always sets the TTL atomically.

use crate::store::{RateLimitHit, RateLimitStore};
use redis::{Client, ConnectionLike};
use std::io;
use std::sync::Arc;
use std::time::Duration;

const WINDOW_SCRIPT: &str = r"
local count = redis.call('INCR', KEYS[1])
if count == 1 then
  redis.call('EXPIRE', KEYS[1], ARGV[1])
end
return count
";

/// Redis-backed fixed-window rate limiter.
pub struct RedisRateLimitStore {
    client: Arc<Client>,
    connection: Arc<crate::store::pool::Pool<redis::Connection>>,
}

impl RedisRateLimitStore {
    /// Connect to Redis. Uses `ION_OF_NOTES_REDIS_POOL_SIZE` (default 8) and a
    /// 5 s acquire timeout for pooled connections.
    pub fn open(url: &str) -> io::Result<Self> {
        let client = Arc::new(Client::open(url).map_err(io::Error::other)?);
        let max = std::env::var("ION_OF_NOTES_REDIS_POOL_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| (1..=64).contains(value))
            .unwrap_or(8);
        let factory_client = Arc::clone(&client);
        let connection = crate::store::pool::Pool::with_validator(
            max,
            Duration::from_secs(5),
            move || {
                let connection = factory_client.get_connection().map_err(io::Error::other)?;
                connection
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .map_err(io::Error::other)?;
                connection
                    .set_write_timeout(Some(Duration::from_secs(5)))
                    .map_err(io::Error::other)?;
                Ok(connection)
            },
            |connection| connection.is_open(),
        );
        {
            let _connection = connection.checkout()?;
        }
        Ok(Self { client, connection })
    }

    fn connection(&self) -> io::Result<crate::store::pool::Pooled<'_, redis::Connection>> {
        self.connection.checkout()
    }
}

impl RateLimitStore for RedisRateLimitStore {
    fn check(&self, key: &str, window_secs: u64, limit: u32, now: u64) -> io::Result<RateLimitHit> {
        if limit == 0 {
            return Ok(RateLimitHit {
                allowed: true,
                retry_after: 0,
            });
        }
        let window_secs = window_secs.max(1);
        let window_start = now - (now % window_secs);
        let redis_key = format!("ion:rate:{key}:{window_start}");
        let mut connection = self.connection().map_err(io::Error::other)?;
        let count: u64 = redis::Script::new(WINDOW_SCRIPT)
            .key(redis_key)
            .arg(window_secs)
            .invoke(&mut *connection)
            .map_err(io::Error::other)?;
        if count > u64::from(limit) {
            Ok(RateLimitHit {
                allowed: false,
                retry_after: window_secs.saturating_sub(now - window_start).max(1),
            })
        } else {
            Ok(RateLimitHit {
                allowed: true,
                retry_after: 0,
            })
        }
    }

    fn health(&self) -> io::Result<()> {
        let mut connection = self.connection()?;
        let reply: String = redis::cmd("PING")
            .query(&mut *connection)
            .map_err(io::Error::other)?;
        if reply == "PONG" {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "unexpected Redis PING reply: {reply}"
            )))
        }
    }
}

impl std::fmt::Debug for RedisRateLimitStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedisRateLimitStore")
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}
