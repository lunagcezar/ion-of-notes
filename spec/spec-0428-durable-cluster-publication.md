# Spec 428 — Persist recoverable cluster publication work

## Purpose and scope

Complete the document-delivery boundary of ADR-024 and the restart portion of
R8-01 and R8-05. Store durable publication records in the same transaction as
clustered workspace or collaboration writes. Presence and awareness use the
existing process-local queue. Authentication mutations remain governed by the
auth store; account/session invalidation is outside the document transaction.

## Acceptance criteria

- Given a durable document write, when delivery fails and a node restarts,
  then another node can deliver the same publication for that workspace.
- Given a rejected snapshot write, when a node polls, then it finds no
  publication for that attempt.
- Given an event bus acknowledges an event and the store fails to remove it,
  when delivery is retried within retained history, then the same event identity
  reuses the original bus sequence and the next pending record stays ordered.

## Test scenarios and plan

- [x] Stop a node after a successful REST write while the bus is unavailable.
  Reopen the durable store and observe the event identity on another node.
- [x] Exercise failed document writes and one failed publication acknowledgment.
- [x] Use the durable transactional adapter in the two-node cluster harness.
  Exercise the on-disk database through reopen and check the optional
  PostgreSQL adapter with its feature enabled.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster
  committed_cluster_event_is_delivered_after_publisher_restart` found no
  event after dropping the originating node.
- Green, `cargo test --locked --all-targets --no-default-features
  --no-fail-fast --quiet` (539 tests), and a subsequent run of
  `cargo test --locked --no-default-features --test cluster --test migrations
  --test release` (36 tests).
- Green, `cargo test --locked --no-default-features --features postgres
  --test postgres_store` with a disposable PostgreSQL 16 Alpine container.
  The live test exercised a reopened store, acknowledgment and transaction
  rollback on a duplicate publication ID.
- Green, `cargo clippy --no-default-features --features postgres
  --test postgres_store --test cluster -- -D warnings` and `git diff --check`.
