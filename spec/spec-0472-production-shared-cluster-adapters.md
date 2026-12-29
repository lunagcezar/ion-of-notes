# Spec 472 - Production shared PostgreSQL adapters and multi-node wiring

## Purpose and scope

Implement the production shared adapters behind the existing multi-node
coordination ports and wire them into the `multi-node-self-hosted` startup
path. This spec covers schema migration v6, the PostgreSQL
`RevisionCoordinator`, `WorkerCoordinator`, `ClusterEventBus` and
`ContentStore` adapters, shared content directory selection, readiness probes,
fail-closed configuration and the synchronous-store/async-runtime boundary fix
for HTTP and WebSocket handlers. The independent container rehearsal and
readiness evidence are recorded in spec 473.

## Evidence

- Spec 470 recorded that `app::serve` always resolved runtime features with
  cluster wiring disabled and that only in-memory coordination adapters were
  selected. `multi-node-self-hosted` therefore had to fail closed.
- `RevisionCoordinator`, `WorkerCoordinator`, `ClusterEventBus` and
  `ContentStore` already had ports and deterministic in-memory fixtures; no
  production adapter existed.
- PostgreSQL schema v5 covered workspace/collaboration/auth, publications,
  mutation outcomes and CRDT documents, but not shared leases, event-log
  retention or content bodies.
- Starting the external image in multi-node mode exposed a runtime panic:
  synchronous `postgres::Client` calls made directly from Tokio worker threads
  tried to create a nested runtime. `/ready`, `/metrics`, media auth and
  WebSocket handlers touched synchronous stores outside `spawn_blocking`.

## Acceptance criteria

- Given a PostgreSQL database opened by `PostgresStore`, when migration v6
  applies, then shared workspace leases, worker leases, event sequences,
  retained events and content objects exist with a forward-only schema version
  check.
- Given two independent `PostgresSharedAdapters` instances, when one holds a
  workspace lease then another node cannot acquire it until release or expiry,
  stale commits fail with permission/stale errors, and a later lease returns
  the latest mirrored revision.
- Given two nodes claiming the same worker job, then only one owner holds an
  active lease; reclaiming after expiry raises the generation, stale renew or
  release calls have no effect, and ownership survives connection pooling.
- Given shared events published from either node, then sequences are
  monotonic, repeated publication IDs return the original sequence, resume
  returns ordered bounded pages, retention gaps report `reset_required`, and a
  subscribed receiver observes cross-node events.
- Given shared content put from one node, then another node reads length,
  exact bounded byte ranges, listing and deletion through the shared backend,
  and invalid ids are rejected.
- Given a multi-node configuration, then startup requires PostgreSQL, Redis and
  their compiled features, a non-empty node id, shared media/realtime/worker
  declarations and explicit shared cluster wiring. Missing prerequisites exit
  non-zero with an actionable error.
- Given multi-node startup with `ION_OF_NOTES_SHARED_CONTENT_DIR`, then content
  uses that shared filesystem directory; otherwise it uses the PostgreSQL
  content adapter. `/ready` probes the configured content backend, cluster
  revision store and shared rate limiter and returns 503 when any is
  unavailable.
- Given PostgreSQL or Redis restarts, then bounded connect/read/user timeouts
  and pooled-connection validation discard closed connections instead of
  hanging or reusing them indefinitely.
- Given async HTTP/WebSocket handlers touching synchronous stores, then those
  calls run on blocking tasks so the server works with the synchronous
  PostgreSQL and Redis clients.

## Test scenarios (written before implementation)

1. `tests/multi_node_postgres.rs`
   - `postgres_shared_adapters_coordinate_leases_workers_events_and_content`
     exercises lease exclusivity/expiry/monotonic revisions, worker generation
     fencing and release, content put/get/range/list/delete and event
     publish/idempotence/resume/retention reset/subscription from two
     independent PostgreSQL pools.
   - `postgres_multi_node_servers_share_rest_crdt_media_and_restart_state`
     runs two `WorkspaceServer` instances with PostgreSQL storage and shared
     adapters through REST page writes, shared sessions, authoritative CRDT
     replacement and peer edit convergence, media reads and a third restarted
     node.
2. `tests/cluster.rs`
   - `runtime_backend_resolution_requires_matching_compiled_adapters` requires
     a PostgreSQL URL, Redis URL and compiled Redis feature for multi-node
     mode and preserves `ION_OF_NOTES_SHARED_CONTENT_DIR` selection.
3. `tests/pool.rs`
   - `pool_discards_closed_connections_instead_of_reusing_them` verifies that
     invalid checked-in connections decrement live counts and are replaced.
4. `tests/redis_limits.rs`
   - `redis_rate_limit_when_configured` verifies the shared store health probe.
5. `scripts/powershell/smoke-external.ps1` / CI adapter job run the new PostgreSQL adapter
   test with the existing external adapter tests.
6. Container startup with multi-node environment validates successful startup
   and missing node id / missing Redis / local media fail-closed exits
   (exercised by the spec 473 rehearsal).

## Design

- `src/store/postgres.rs` adds migration v6 and uses a bounded pool with
  closed-client validation plus connect, TCP user timeout and application name.
- `src/cluster/postgres.rs` implements all four ports on the shared PostgreSQL
  pool. Workspace operations and event append use advisory locks inside
  transactions; event resume reads a repeatable-read snapshot; content range
  reads use database `substring`.
- `src/cluster/deployment.rs` adds `MultiNodeRequiresRedis` and records the
  optional shared content directory in `RuntimeBackend`.
- `src/app.rs` opens PostgreSQL once for multi-node mode, builds the server and
  attaches `ClusterWiring` with PostgreSQL shared adapters and either the
  configured `LocalContentStore` or the PostgreSQL content store. Startup checks
  readiness before listening.
- `src/server/web/` moves readiness, metrics, media authentication/metadata and
  WebSocket session server access into `spawn_blocking`, matching the existing
  synchronous-server-in-async-adapter contract.
- `ClusterWiring::attach_cluster` installs the wiring's content store as the
  server's upload backend.

## Plan / tasks

- [x] Add schema migration v6 and pool validation/timeout hardening.
- [x] Implement PostgreSQL shared coordination adapters.
- [x] Require Redis in multi-node resolution and preserve shared content path.
- [x] Wire clustered PostgreSQL startup and readiness probes.
- [x] Move synchronous store access in async HTTP/WebSocket handlers to
      blocking tasks.
- [x] Add opt-in PostgreSQL adapter/server tests and update existing adapter
      test runners.
- [x] Update multi-node/deployment/data-model/testing/architecture docs.
