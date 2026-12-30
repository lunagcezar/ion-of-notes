# Spec 0702: Bounded idempotency cache and durable receipt retention

## Purpose and scope

Close R21-08: the server kept idempotency responses in an unbounded
`BTreeMap` and durable receipts without a retention policy. Bound the in-memory
cache by entries, bytes and age, persist a receipt timestamp, enforce the
retention window when loading durable receipts, prune old durable receipts, and
expose cache/retention metrics and environment configuration.

## Evidence used

- R21-08 static inspection of `src/server.rs`, `src/server/routes/v2.rs` and
  `crates/ion-client/src/lib.rs`.
- Spec 0681/0697 durable receipts and mutation outcomes.

## Acceptance criteria

- **Given** an in-memory server configured with two cache entries, **when**
  three keyed mutations complete, **then** the cache contains at most two
  entries, stays within its byte budget, and records an eviction.
- **Given** a SQLite server configured with a retention window, **when** an
  expired receipt exists, **then** it is not replayed, is deleted on load, and
  `prune_idempotent_responses` removes old durable receipts while preserving
  recent ones.
- **Given** `/metrics`, **then** idempotency cache entries, bytes, bounds,
  retention, evictions and expirations are exposed.
- **Given** deployment environment variables
  `ION_OF_NOTES_IDEMPOTENCY_CACHE_ENTRIES`,
  `ION_OF_NOTES_IDEMPOTENCY_CACHE_BYTES` and
  `ION_OF_NOTES_IDEMPOTENCY_RETENTION_SECS`, **then** the HTTP server applies
  the configured bounds and rejects invalid values.

## Test scenarios

- `tests/remote.rs`:
  `idempotency_cache_bounds_and_durable_retention_are_explicit`
- Existing `/metrics` web test and idempotency replay tests.

## Plan and task list

1. Replace the unbounded map with an entry/byte/TTL-bounded cache and stats.
2. Add receipt `created_at`, durable delete/prune port methods for SQLite and
   PostgreSQL, and retention enforcement on load.
3. Expose metrics and deployment configuration; document the retry window.
4. Run targeted and full gates; update docs, changelog and spec index.

## Verification

- `idempotency_cache_bounds_and_durable_retention_are_explicit` passed: entry
  bound, byte bound, eviction, expired receipt rejection/deletion and durable
  prune of exactly one old receipt.
- `cargo check --no-default-features --features postgres` passed.
