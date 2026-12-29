# Spec 429 — Reconcile uncertain cluster mutation outcomes

## Purpose and scope

Complete the operation-identity boundary of ADR-024 and R8-05. Accept an
optional `Idempotency-Key` on clustered v2 document writes and store the
operation outcome with the accepted snapshot and publication record. Clustered
WebSocket CRDT writes use the page and update bytes as the operation intent.

## Acceptance criteria

- Given an accepted keyed write whose response was lost, when the same member
  retries the same request with its key, then the server returns the durable
  workspace and collaboration revisions without writing again.
- Given an existing key, when that member uses it for a different request,
  then the server returns a conflict. Another member cannot retrieve the
  first member's outcome by using the same key.
- Given failure before the transaction commits, when the client retries its
  key, then the valid retry can commit. If the transaction commits before
  reporting an error, the retry still retrieves its accepted outcome.
- Given a WebSocket repeats an accepted CRDT update for the same page and
  member, then the server returns the update without advancing the revision.

## Test scenarios and plan

- [x] Lose the initial response and retry after node restart, then verify one
  persisted page and one publication.
- [x] Inject a failed commit and an error after a successful commit, verify key
  reuse rules and prevent duplicate document changes.
- [x] Exercise repeated CRDT updates through the clustered service and its
  existing WebSocket smoke harness.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster
  keyed_cluster_write_reconciles_after_response_loss_and_restart` created a
  second page with HTTP 201 when replaying the accepted request.
- Green, `cargo test --locked --no-default-features --test cluster --test
  migrations --test release --test limits` (53 tests) and
  `cargo test --locked --all-targets --no-default-features --no-fail-fast
  --quiet` (541 tests).
- Green, `cargo test --locked --no-default-features --features postgres
  --test postgres_store` against a disposable PostgreSQL 16 database, including
  reopened outcome lookup and rollback on duplicate mutation identity.
- Green, `cargo fmt --check` and `cargo clippy --no-default-features
  --features postgres --test postgres_store --test cluster -- -D warnings`.
