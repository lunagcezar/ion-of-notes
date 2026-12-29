# Spec 556 - Durable deferred ownership cleanup across restarts (schema v16)

## Purpose and scope

Close the process-local deferred-cleanup residual from spec 543. A workspace
cleanup that could not run within the immediate bounded budget was retained
only in an in-process `VecDeque`; a process exit before retry lost that queue
entry and left the workspace lease to wait for TTL expiry. Persist deferred
token-specific cleanup entries in PostgreSQL so a fresh adapter can recover
and resolve them before TTL expires.

## Acceptance criteria

- Schema migration v16 creates
  `cluster_deferred_ownership_cleanups(workspace_id, node_id, token,
  recorded_at_ms)` with primary key `(workspace_id, token)` and a recorded-at
  index. `latest` becomes `16i32`; v6/v7/v8 migration rollback tests recreate
  earlier schema shapes including dropping the v16 table and expect version 16.
- Failed immediate workspace cleanup still enqueues in the bounded in-process
  queue and persists the exact workspace/node/token tuple with
  `ON CONFLICT DO NOTHING`; inserts trim the durable queue to at most 64
  entries ordered by newest `recorded_at_ms`. Persistence errors are logged and
  leave the in-process fallback intact without replacing the primary error.
- `retry_deferred_ownership_cleanups()` loads durable entries into the bounded
  in-process queue before draining up to 16 entries, deletes each durable row
  after successful exact cleanup, and records recovered metrics. The operation
  remains bounded by the cleanup pool-checkout budget.
- `durable_deferred_workspace_cleanup_count()` exposes the durable queue size
  through the bounded pool for diagnostics and tests.
- Regression
  `tests/multi_node_postgres/ownership.rs::postgres_deferred_workspace_cleanup_survives_restart_and_retries`
  proves durable persistence, a fresh adapter with no in-process queue
  recovering the entry after contention clears, cleared workspace lease state,
  emptied durable table and recovered metrics; existing uncertainty test also
  checks durable count before/after retry.
- Test database truncation includes the new table.

## Design

`src/store/postgres/migrations.rs` adds additive v16.
`src/cluster/postgres/ownership.rs` adds persist/load/delete helpers and
deletes durable rows after successful drain; `mod.rs` wires enqueue and retry
through the existing pool/deadline and re-exports the count method via the
adapter. `leases.rs` passes its client to the enqueue path. In-memory queue and
lease TTL remain bounded fast-path and final safeguards.

## Verification

Required PostgreSQL multi-node tests pass for schema migration, uncertainty
recovery and restart recovery; clippy with `postgres,redis` and the full gate
are green.

## Residual limitations

Durable cleanup entries are capped at 64 like the in-process queue; if that
cap is exceeded or the durable row is lost, lease TTL remains the final
safeguard.
