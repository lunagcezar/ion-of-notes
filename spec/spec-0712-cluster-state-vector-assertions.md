# Spec 0712: Stabilize cluster CRDT state-vector assertions

## Purpose and scope

The full R21 gate exposed an intermittent failure in
`paused_node_replays_rest_change_then_crdt_update_without_duplication`: two
nodes with identical Yrs state encoded the same state-vector map in different
order, so raw byte equality failed. Compare decoded, sorted state-vector
entries instead, matching the existing helper used by newer cluster tests.

## Evidence used

- Full-gate failure at `tests/cluster.rs:4294`: decoded entries were identical
  but encoded byte order differed.
- Existing `assert_same_state_vector` helper in `tests/cluster.rs`.

## Acceptance criteria

- **Given** two nodes with semantically identical CRDT state vectors, **when**
  their encoded bytes differ only by map iteration order, **then** the tests
  pass using sorted decoded entries.
- **Given** differing client clocks, **then** the assertion still fails.

## Test scenarios

- `tests/cluster.rs`:
  `paused_node_replays_rest_change_then_crdt_update_without_duplication`
  repeated five times, plus the existing reset/authoritative-generation tests.

## Plan and task list

1. Replace raw state-vector byte comparisons with `assert_same_state_vector`
   in the affected tests.
2. Run repeated targeted tests and the full cluster suite.

## Verification

- Targeted test passed 5/5 consecutive runs; full `cargo test --test cluster`
  passed.
