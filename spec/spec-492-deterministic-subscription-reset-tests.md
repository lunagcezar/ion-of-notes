# Spec 492 - Deterministic PostgreSQL subscription reset tests

## Purpose and scope

Correct R14-08: the subscription reset regression published four events while
a background subscriber polled every 50 ms and assumed the subscriber would
not consume intermediate events before eviction. If the subscriber was caught
up at an intermediate point, no retained-history gap existed and the assertion
failed (`left: None, right: Some(9)`) even though reset delivery worked when a
real gap occurred.

## Reproduced failure sequence

1. `events_b.subscribe("ws-events")` starts a background polling thread at the
   current latest sequence.
2. The test publishes four events as fast as possible, then expects the next
   poll to report `ResetRequired { latest_seq: 9 }`.
3. On a fast producer run, the subscriber polls after an intermediate event,
   advances its cursor inside the retained window, and therefore receives
   ordinary `Event` messages instead of a reset. The test fails intermittently
   despite correct reset semantics.

## Acceptance criteria

- Subscription tests establish an explicit known cursor rather than relying
  on producer/thread timing.
- A subscriber whose cursor is outside the retained range receives exactly
  one `ResetRequired { latest_seq }` and no stale retained events.
- After that reset the subscriber resumes from the reported latest sequence
  and receives a subsequent event.
- A subscriber whose cursor remains inside/at the current retained window
  receives ordinary `Event` deliveries and no spurious reset.
- `ClusterEventBus::subscribe` continues to start at the current latest
  sequence for live clients; tests can open a stream from an explicit cursor.

## Design and implementation

- `PostgresSharedAdapters` now stores `subscribe_poll` (default 50 ms) with a
  `with_subscribe_poll(Duration)` builder for test/tuning use.
- Extracted `spawn_subscription(workspace_id, initial_seq)`; the trait
  `subscribe` reads `latest_seq` and spawns from it, preserving live behavior.
- Added public `PostgresSharedAdapters::subscribe_from(workspace_id, since)`
  to model a known paused cursor and observe the actual subscription thread
  and reset/resume protocol deterministically.
- The existing shared-adapter regression now uses `subscribe_from("ws-events",
  1)` after capacity three has retained events 3..=5, asserting one reset to
  sequence 5 and failing if any stale event arrives.
- New `postgres_subscription_reset_requires_gap_and_delivers_current_cursor_events`
  publishes five events with capacity three, subscribes from cursor 1 (gap),
  asserts a single reset to 5, publishes event 6 and asserts event 6 after the
  reset; then subscribes from cursor 6, publishes event 7, asserts event 7 and
  no reset and verifies `resume(6)` reports no reset with only event 7.

Alternatives considered:
- *Sleep longer between publishes*: would still be timing-dependent and
  slower; rejected.
- *Only test `resume` directly*: would miss the subscription thread's
  reset/resume delivery loop; the explicit-cursor subscription exercises the
  real thread without a race.

## Tests (red before implementation, green after)

- `tests/multi_node_postgres.rs::postgres_subscription_reset_requires_gap_and_delivers_current_cursor_events`
  covers gapped cursor reset, post-reset continuation, current cursor delivery
  and no-reset `resume`.
- `postgres_shared_adapters_coordinate_leases_workers_events_and_content`'s
  reset section now uses explicit cursor 1 instead of racing a subscriber
  against four publications.
- Before the fix, repeated runs could fail with `None != Some(9)` or miss an
  intermediate event; after the fix the retained range is computed from fixed
  database state before the subscription starts.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_subscription_reset_requires_gap_and_delivers_current_cursor_events -- --test-threads=1`
  passed.
- `postgres_shared_adapters_coordinate_leases_workers_events_and_content`
  passed against disposable PostgreSQL 16.

## Remaining limitations

- `subscribe_from` is a PostgreSQL adapter method; other event-bus
  implementations still expose only the live `subscribe` entry point, so this
  deterministic fixture is not yet shared across all adapters.
- Polling subscriptions remain eventual (one poll interval); reset delivery is
  explicit but not push-driven.
