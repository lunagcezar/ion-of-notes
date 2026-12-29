# Spec 528 - Cross-path failure, unrelated-write and restart regression matrix

## Purpose and scope

Address R16-01/R16-02/R16-04 regression-matrix requirements from the sixteenth
deep code review. Exercise rejected and cross-node mutations across
membership, sharing, account, comment, workspace and CRDT paths through a
read, an unrelated successful write and a fresh-node restart.

## Acceptance criteria

- A shared regression matrix covers rejected membership, share, account
  profile, comment, whole-workspace replacement and CRDT mutations:
  failure response, recovery read, unrelated page write and fresh-node
  restart must all observe the mutation as absent.
- Real PostgreSQL two-node coverage proves membership, sharing, account,
  comment, workspace replacement and CRDT changes on one node survive an
  unrelated write on a stale peer and remain present after a fresh node
  starts.
- Fixture state is reset between PostgreSQL tests and all assertions inspect
  authoritative loaded state, not only coordinator responses.

## Design

`tests/cluster.rs::failed_mutation_matrix_stays_absent_through_read_unrelated_write_and_restart`
runs the failure/read/write/restart helper for each mutation family with
`SharedStore` failure injection. `tests/multi_node_postgres.rs::postgres_cross_node_matrix_preserves_state_across_unrelated_writes_and_restart`
runs the real PostgreSQL multi-node equivalent including CRDT convergence.

## Verification

`cargo test --locked --no-default-features --test cluster failed_mutation_matrix_stays_absent_through_read_unrelated_write_and_restart`
and the required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

The failure matrix uses the shared in-memory cluster store for deterministic
fault injection; the PostgreSQL matrix verifies cross-node and restart
persistence without an injected storage outage.
