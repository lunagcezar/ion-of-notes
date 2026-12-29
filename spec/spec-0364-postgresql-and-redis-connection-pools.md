# Spec 364 - Connection pooling for PostgreSQL and Redis adapters

Replace the single connection behind a process-wide mutex in the PostgreSQL
and Redis adapters with bounded connection pools, so concurrent HTTP/WebSocket
operations no longer serialize on one connection and recover from broken
connections predictably. Docker is available in the development environment to
run disposable PostgreSQL/Redis for integration verification.

## Purpose and scope

- Pool PostgreSQL connections for `PostgresStore` and Redis connections for
  `RedisRateLimitStore`, with configurable/sane pool size, acquire timeout,
  connect timeout, idle/recycle policy and bounded retry on closed connections.
- Preserve transaction semantics: a snapshot save still runs workspace +
  collaboration/auth writes in one PostgreSQL transaction on one pooled
  connection; no statement leaks across transactions/tasks.
- Keep optional features (`postgres`, `redis`, `external`) and default builds
  unchanged; close pools on shutdown; surface pool exhaustion as a bounded
  service error, not a panic or unbounded wait.
- Add integration tests (opt-in via env URLs, runnable with Docker) proving
  parallel reads/writes, transaction atomicity, failure recovery and limit
  behavior; document how to run them locally and in CI.
- Out of scope: multi-node realtime fan-out, schema migrations (spec 365),
  statement/query caching, automatic failover or read replicas.

## Evidence

- `src/store/postgres.rs` holds `Arc<Mutex<Client>>`; `src/store/redis_store.rs`
  holds `Arc<Mutex<Connection>>`; both wrap a single connection.
- `docs/adr/adr-016-postgres-and-redis.md` defines optional adapters and env
  selection; `docs/engineering/performance-roadmap.md`/review notes record pooling as a
  multi-instance follow-up.
- Existing opt-in integration tests: `tests/postgres_store.rs`,
  `tests/redis_limits.rs`; `scripts/powershell/smoke-external.ps1` starts disposable
  PostgreSQL/Redis containers.
- Docker is enabled on the development machine for PostgreSQL (and Redis)
  verification.

## Acceptance criteria

- Given `postgres` is enabled and `ION_OF_NOTES_POSTGRES_URL` is configured,
  when the store opens, then it builds a bounded pool and does not hold a
  process-wide connection mutex on normal operations.
- Given two concurrent authenticated requests performing independent reads or
  writes, when both run against PostgreSQL, then they proceed concurrently
  within pool limits without one waiting for the other's whole request; the
  resulting persisted state is consistent.
- Given a snapshot mutation spanning workspace/collaboration/auth tables, when
  it fails midway, then the transaction rolls back atomically and the pool
  returns a usable connection.
- Given Redis rate-limit checks run concurrently, then they use pooled
  connections, preserve fixed-window counts/expiry semantics and apply timeout
  bounds under pool exhaustion.
- Given a connection is dropped/broken or the database restarts, when the next
  operation runs, then the adapter retries/reconnects within the documented
  policy and returns a typed error if still unavailable; no poisoned mutex leaks
  across requests.
- Given the pool is exhausted, when a request waits, then it times out within
  the configured bound and returns the service-unavailable error path rather
  than blocking indefinitely.
- Given a mixed concurrent integration workload with Docker PostgreSQL/Redis,
  then store round trips, rate-limit windows and snapshot integrity pass; the
  default feature build remains unaffected.

## Test scenarios (written before implementation)

1. `tests/postgres_store.rs` (opt-in): pool creation from URL, concurrent
   independent reads/writes, transaction rollback, reconnect after server
   restart/terminated backend, pool exhaustion timeout.
2. `tests/redis_limits.rs` (opt-in): concurrent increments/expiry, pool
   exhaustion/connection loss behavior, window reset.
3. `tests/shared_limits.rs`: SQLite shared limiter regression unchanged.
4. `tests/persistence.rs`/store contract suite: SnapshotStore atomicity and
   reload with PostgreSQL pool; JSON/SQLite behavior unchanged.
5. Documentation/script check: Docker commands for local opt-in verification
   and `scripts/smoke-external` remain usable.

## Design

- Use a small, maintained pool crate compatible with the `postgres`/`redis`
  APIs or implement a minimal semaphore-backed connection pool if dependency
  cost is lower; wrap checkout/acquire timeouts and connection health checks.
- Keep adapters behind the existing store/rate-limit ports; no pool types leak
  into core or HTTP modules. Transactions acquire exactly one connection.
- Add optional pool-size/timeout configuration with safe defaults and document
  them in `docs/operations/deployment.md`/`.env.example`; metrics for active/idle/waiters
  where practical.

## Plan

- [ ] Add opt-in failing tests for concurrency, rollback, reconnect and
  exhaustion using Docker PostgreSQL/Redis.
- [ ] Replace mutex-wrapped clients with bounded pools in both adapters.
- [ ] Add config parsing, metrics/errors and docs.
- [ ] Run default gate plus opt-in integration tests and fmt/clippy/docs.

## Verification

- PostgreSQL/Redis integration tests pass against Docker services; transaction
  atomicity and reconnect behavior verified; default core/desktop tests and
  server-only build remain green; docs describe local/CI commands.
