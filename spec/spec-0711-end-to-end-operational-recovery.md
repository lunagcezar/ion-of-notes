# Spec 0711: End-to-end operational recovery rehearsal

## Purpose and scope

Exercise the shipped Axum listener with SQLite across a real process-boundary
restart: send a keyed page creation over HTTP, stop the listener, reopen
storage and server, replay the same request, verify the response succeeds
without duplicating the page, and observe idempotency cache metrics.

## Evidence used

- R21-01/R21-04/R21-08 fixes and spec 0697/0700/0702 tests.
- Existing real-listener smoke suite in `tests/smoke.rs`.

## Acceptance criteria

- **Given** a SQLite-backed server served by the real Axum listener, **when**
  a keyed create-page request is sent, **then** it returns 201 and `/metrics`
  exposes the idempotency cache entry.
- **Given** the listener and server are restarted from the same SQLite
  database, **when** the same keyed request is replayed over HTTP, **then** it
  succeeds and durable storage still contains exactly one page.

## Test scenarios

- `tests/smoke.rs`:
  `real_listener_keyed_mutation_survives_restart_and_replays`

## Plan and task list

1. Add the real-listener SQLite restart/replay smoke test.
2. Assert metrics exposure and durable single-page outcome.
3. Update docs and commit.

## Verification

- `cargo test --test smoke real_listener_keyed_mutation_survives_restart_and_replays`
  passed.
