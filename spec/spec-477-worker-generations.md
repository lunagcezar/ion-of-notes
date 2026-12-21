# Spec 477 - Preserve worker ownership generations across release

## Purpose and scope
Released worker lease rows retain their monotonically increasing generation instead of being deleted and recreated at generation one.

## Acceptance criteria
- Delayed release and renewal from older generations cannot affect newer ownership.
- Stale worker identities remain distinguishable on PostgreSQL and match in-memory generation behavior.
- `postgres_shared_adapters_coordinate_leases_workers_events_and_content` tracks claim/release/reacquire, delayed release/renew and expired takeover.

## Test scenarios
- PostgreSQL worker release updates ownership to empty and claim increments the retained generation.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
