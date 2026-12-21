# Spec 480 - Explicit cluster subscription reset semantics

## Purpose and scope
Cluster event subscriptions deliver a typed event stream with an explicit `ResetRequired` signal when retained history is gapped instead of silently advancing.

## Acceptance criteria
- Both in-memory and PostgreSQL event bus subscriptions use `ClusterSubscriptionEvent` and preserve publication deduplication.
- Subscribers can distinguish continuous envelopes from a history discontinuity.
- `postgres_shared_adapters_coordinate_leases_workers_events_and_content` verifies `ClusterSubscriptionEvent::ResetRequired` after retention eviction and existing cluster tests were updated.

## Test scenarios
- Event bus trait/subscription loop and callers updated.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
