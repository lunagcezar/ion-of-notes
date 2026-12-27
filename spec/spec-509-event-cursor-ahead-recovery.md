# Spec 509 - Explicit recovery for event cursors ahead of authoritative history

## Purpose and scope

Fix R15-05 from the fifteenth deep code review. `resume` only detected a
cursor before retained history; a cursor greater than the latest authoritative
sequence returned no events and no reset, so a restored/replaced event history
could appear current.

## Acceptance criteria

- PostgreSQL and in-memory `resume` set `reset_required = true` when `since`
  exceeds the authoritative latest sequence (including empty history).
- Cursor before retained history still requires reset; cursor equal to latest
  is current; cursor within retained history returns the suffix.
- A subscription initialized with an ahead cursor emits `ResetRequired
  { latest_seq }` and then delivers events published after the reset.
- Consumer progress no longer classifies an applied cursor greater than the
  target as `Current`; it reports an explicit `Ahead { applied, target }`
  discontinuity (server catch-up treats it as pending until a pull resets).
- Nonexistent/empty event history with cursor 0 remains current; cursor > 0
  requires reset.

## Tests

- `tests/multi_node_postgres.rs::postgres_cursor_ahead_of_latest_sequence_requires_reset`:
  publish 1 event; cursor 10 requires reset with empty events and latest 1;
  cursor 1 current; cursor 0 returns event 1; subscription from 10 emits reset
  then receives seq 2 after publish.
  Red baseline: failed with `cursor 10 ahead of latest 1 must require reset`.
- `tests/cluster.rs::cross_instance_events_preserve_order_resume_and_fail_over`:
  added in-memory ahead/current/empty-history assertions.

## Implementation

- `src/cluster/postgres/events.rs` and `src/cluster/events.rs` reset when
  `since > latest`.
- `src/cluster/events.rs` adds `ClusterEventProgress::Ahead`.
- `src/cluster/consumption.rs` compares cursor ordering instead of treating
  every `applied >= target` as current.
- `src/server/cluster.rs` maps `Ahead` into pending catch-up/error handling.

## Residual limitations

- A durable stream generation identifier (changing when restored history is
  installed) remains a longer-term alternative; current detection covers
  numeric cursors ahead of the authoritative sequence.
- Physical Android checks remain out of scope.
