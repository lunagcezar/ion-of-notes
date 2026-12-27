# Spec 515 - Explicit subscription initialization failure propagation

## Purpose and scope

Address R15-10 from the fifteenth deep code review. PostgreSQL
`ClusterEventBus::subscribe` used `latest_seq(workspace_id).unwrap_or(0)`, so
a failed sequence lookup silently started a subscription at zero, replaying
history or hiding the failure.

## Acceptance criteria

- `subscribe` propagates `latest_seq` database failures as `Err` from the
  `io::Result` API instead of defaulting to cursor 0.
- Successful subscriptions still initialize at the current authoritative
  latest sequence and work after transient failure recovery.
- Regression test renames `cluster_event_sequences` to force the lookup error,
  verifies `subscribe` returns an error (rather than a receiver), restores the
  table, and verifies a subsequent subscription succeeds.
- Red baseline: failed with `subscribe must propagate latest_seq lookup
  failure: broadcast::Receiver`.

## Tests

`tests/multi_node_postgres.rs::postgres_subscription_initialization_propagates_sequence_lookup_failure`.

## Implementation

- `src/cluster/postgres/events.rs`: `let last = self.latest_seq(workspace_id)?;`.
- No subscription API shape changes; in-memory subscribe keeps broadcast
  semantics.

## Verification

Targeted PostgreSQL test passed after the change.

## Residual limitations

- Explicit historical replay mode for a subscriber intentionally starting at
  zero remains available through `subscribe_from`; callers choose it
  explicitly.
- Physical Android verification remains out of scope.
