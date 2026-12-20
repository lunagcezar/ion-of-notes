# Spec 425 — Coordinate and diagnose concurrent SQLite writers

## Purpose and scope

Address R8-04. The crash recovery test can time out after an unexpected
writer exit without identifying the failed operation. Exercise deliberate
write overlap and preserve concrete diagnostics from each child.

## Acceptance criteria

- Given two independent writers, when both have opened the database and
  loaded the workspace, then a shared barrier releases them into concurrent
  writes. Both acknowledge at least two writes before interruption.
- Given a child exits before the expected phase, when the parent polls its
  status, then it reports that exit, the last phase and the child's error
  output. A deadline is a fallback for stuck children.
- Given the writers are killed, when the parent reopens SQLite, then its
  integrity check passes and the snapshot title and revision agree.

## Test scenarios and plan

- [x] Start a real child with an invalid database path to verify that the
  process exposes its last phase and the database open failure.
- [x] Coordinate the existing single- and multi-process crash scenarios and
  retain the acknowledged-state and WAL recovery assertions.
- [x] Execute the process smoke tests and the integration suite.

## Verification

- Red, `cargo test --locked --no-default-features --test crash_recovery
  child_reports_last_phase_when_database_open_fails` reproduced missing phase
  output. Before coordinating rounds, the upgraded harness also caught a
  `database is locked` error on the first write after startup.
- Green, `cargo test --locked --no-default-features --test crash_recovery`
  (four process tests, repeated 15 times), `cargo fmt --check`, and
  `cargo clippy --test crash_recovery --no-default-features -- -D warnings`.
- Green, `cargo test --locked --all-targets --no-fail-fast --quiet`
  (763 tests).
