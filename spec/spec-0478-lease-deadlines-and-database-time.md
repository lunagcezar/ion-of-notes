# Spec 478 - Bounded lease acquisition deadlines and authoritative database time

## Purpose and scope
Lease acquisition applies the complete caller timeout budget to pool checkout, advisory-lock acquisition and commit checks.

## Acceptance criteria
- Lease and worker expiry decisions use PostgreSQL clock time while local monotonic time measures request deadlines.
- A lock held longer than the requested timeout cannot let lease acquisition succeed late; same-node reacquisition receives a distinct fencing token.
- `postgres_lease_acquisition_enforces_timeout_and_database_time` holds the advisory lock and asserts timeout duration, DB-time expiry and token distinctness.

## Test scenarios
- Bounded pool checkout, try-advisory-lock polling and PostgreSQL clock helpers implemented.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
