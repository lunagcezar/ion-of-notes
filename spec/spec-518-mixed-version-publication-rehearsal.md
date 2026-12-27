# Spec 518 - Mixed-version interrupted publication retention rehearsal

## Purpose and scope

Address the process-level compatibility rehearsal recommendation of R15-04/
R15-03 from the fifteenth review: exercise an old-schema writer commit,
interrupted pending acknowledgement, event eviction and current-node retry
across independent PostgreSQL connections.

## Acceptance criteria

- The regression uses separate PostgreSQL connections to model old and current
  processes.
- Old writer commits sequence 1 event + durable pending publication in one
  transaction and is interrupted before acknowledgement.
- Current adapter publishes sequence 2 with event capacity 1, evicting the
  retained legacy event.
- The database trigger-created identity preserves the pending identity;
  retrying through `publish_record` returns original sequence 1.
- Pending publication remains until acknowledged; a fresh adapter instance
  (restart) still resolves the original sequence.

## Tests

`tests/multi_node_postgres.rs::postgres_mixed_version_interrupted_publication_rehearsal`.

## Implementation

- Test-only rehearsal using real PostgreSQL connections; relies on schema v13
  trigger and v14 timestamp/default from specs 507/508.

## Verification

Targeted PostgreSQL test passed.

## Residual limitations

- This is a multi-connection process-shaped integration rehearsal, not the full
  Docker image rolling migration rehearsal; the latter remains documented with
  its last recorded schema version in spec 520.
- Physical Android verification remains out of scope.
