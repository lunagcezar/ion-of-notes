# Spec 0697: Atomic mutation effect and idempotency outcome persistence

## Purpose and scope

Close R21-01: a keyed v2 mutation persisted its workspace/collaboration effect
before its idempotency receipt. A failure while writing the receipt returned an
error, but after restart the same key executed the mutation again and duplicated
the page. Persist a recoverable mutation outcome in the same durable transaction
as the effect, keep the full response body as an optional replay optimization,
and only populate the in-memory replay cache after durable storage succeeds.

## Evidence used

- R21-01 reproduction: SQLite create-page returned HTTP 503 with one persisted
  page, and retrying the same key after restart persisted a second page.
- Existing spec 0681/0694 idempotency tests and cluster outcome path in
  `ClusterDocumentStore`.

## Acceptance criteria

- **Given** a keyed create-page mutation and a failure while storing the
  response receipt, **when** the mutation is retried after restart with the
  same key, **then** the server returns the recoverable mutation outcome and
  the workspace still contains exactly one page.
- **Given** a failure inside the transaction that writes the mutation outcome,
  **then** the workspace effect rolls back and a retry after removing the
  failure persists exactly one page.
- **Given** a successful keyed mutation, **then** the full response body is
  cached in memory only after durable receipt storage succeeds.
- **Given** SQLite and PostgreSQL snapshot stores, **then** the workspace,
  collaboration state, and mutation outcome are written in one transaction.

## Test scenarios

- `tests/remote.rs`:
  - `keyed_mutation_receipt_failure_replays_atomically_after_restart`
  - `keyed_mutation_outcome_failure_rolls_back_effect`

## Plan and task list

1. Add the two red SQLite tests using a trigger on `cluster_mutations` to fail
   either the receipt-body row or every mutation outcome row.
2. Add atomic outcome persistence to `SnapshotStore`, SQLite and PostgreSQL.
3. Replay durable mutation outcomes for non-clustered servers and cache
   response bodies only after durable success.
4. Run targeted and full gates; update docs, changelog and the spec index.

## Verification

- Red: `keyed_mutation_receipt_failure_replays_atomically_after_restart`
  duplicated the page (`left: 2`, `right: 1`); the outcome-failure test left the
  page persisted (`left: 1`, `right: 0`).
- Green: both tests passed after atomic outcome persistence and durable replay.
- `cargo test --test remote --test persistence --test cluster --test sqlite_store`
  passed.
