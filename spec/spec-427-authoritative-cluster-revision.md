# Spec 427 — Make the committed document revision authoritative

## Purpose and scope

Address the split acceptance boundary in R8-05. Adopt the document transaction
as the authoritative acceptance point defined by ADR-024. Keep publication
durability and mutation identity in specs 428 and 429.

## Acceptance criteria

- Given a clustered write using an atomic snapshot store, when the durable
  commit succeeds and updating the revision mirror fails, then the operation
  succeeds and the next node can recover the accepted revision.
- Given the coordinator cannot grant a lease, when a mutation is attempted,
  then no state is written. A loaded workspace behind the lease's recorded
  revision likewise fails closed.
- Given the paired snapshot adapter cannot commit, when a document mutation
  is attempted, then neither document advances and no change is published.
- Given a replacement snapshot with an old revision and a different ID, when
  the clustered owner installs it, then the server preserves the active scope
  and advances its revision.

## Test scenarios and plan

- [x] Inject revision mirror failure after a REST document mutation, restart
  another node, and verify the durable version and mirror repair.
- [x] Inject lease denial and an atomic snapshot failure, and assert the
  attempted mutation leaves the durable state unaffected.
- [x] Route REST and CRDT acceptance through the same lease/version rules.
  Run the clustered two-node HTTP and WebSocket integration smoke tests.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster
  committed_cluster_mutation_survives_revision_mirror_failure_and_restart`
  returned 503 after accepting the workspace snapshot.
- Green, `cargo test --locked --no-default-features --test cluster` (24 tests,
  including the two-node HTTP and WebSocket smoke).
- Green, `cargo test --locked --all-targets --no-default-features
  --no-fail-fast --quiet` (537 tests), `cargo fmt --check` and
  `cargo clippy --lib --no-default-features -- -D warnings`.
