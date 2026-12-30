# Spec 0681: Idempotent mutations across endpoint failover

## Purpose and scope

Close R20-01: the remote transport retried non-idempotent mutations after a
lost response or 502/503/504, so a committed page create could be executed
again on the next endpoint. This spec makes v2 mutations retry-safe across
failover using `Idempotency-Key`, records durable replay responses, and limits
transport failover to reads or keyed mutations.

## Evidence used

- R20-01 reproduction: two loopback endpoints sharing SQLite duplicated a
  created page after the first endpoint committed and returned a lost-response
  503.
- Existing clustered `Idempotency-Key` handling in `src/server/routes/v2.rs`
  and the `cluster_mutations` table.

## Acceptance criteria

- **Given** a remote client configured with two endpoints, **when** the first
  endpoint commits a v2 mutation and the response is lost, **then** the second
  endpoint replays the stored response without executing the mutation again.
- **Given** a create-page/block/comment/upload request, **then** one logical
  operation produces exactly one stored resource after failover.
- **Given** a mutation request without an `Idempotency-Key`, **then** the
  remote transport does not retry it on another endpoint after a transport
  error or 502/503/504.
- **Given** the same key with a different method/path/payload, **then** the
  server returns `409 conflict`.
- **Given** a restart or another node sharing SQLite/PostgreSQL, **then** the
  stored response is still replayed without duplicating the write.

## Test scenarios

- `tests/remote.rs`:
  - `failover_create_page_after_lost_commit_ack_is_idempotent`
  - existing failover runtime tests remain green.
- `tests/cluster.rs`: existing keyed cluster reconciliation tests remain green.

## Verification

- `cargo test --test remote failover_create_page_after_lost_commit_ack_is_idempotent`
- `cargo test --test remote`
- `cargo test --test cluster keyed_cluster_write`
