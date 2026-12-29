# Spec 380 — Concurrent SQLite initialization

## Purpose and evidence

Resolve sixth-review finding R6-02. The concurrent rate-limit test failed
while opening the database with `SQLITE_BUSY` in the reviewed checkout.
Startup must coordinate journal setup and migrations through SQLite itself so
independent processes receive the same guarantees as threads.

## Acceptance criteria

- Given a fresh or initialized database, when four callers open it together,
  then all stores open and can complete their rate-limit operations.
- Given legacy workspace data, when multiple callers open the database, then
  each sees the same workspace and migration writes cannot race.
- Given a database held by an exclusive writer, when the contention budget
  expires, then the error identifies the initialization phase and database.

## Test scenarios

- Align thread starts with a barrier and verify the 100 allowed and 100 denied
  results from the shared rate-limit test.
- Open fresh, initialized and legacy databases from independent test processes.
  This subprocess test exercises SQLite's actual cross-process locks.
- Hold an exclusive lock and assert that opening fails with operation context.

## Plan

- [x] Record the regression on the existing implementation.
- [x] Bound journal setup contention and coordinate migration writes.
- [x] Run the regression and the quality gate before committing.

## Verification

- Red, `cargo test --locked --test shared_limits` — four passed and two
  failed. The aligned thread starts reproduced `SQLITE_BUSY` during open.
  The exclusive-lock test received only `database is locked`.
- Green, `cargo test --locked --test shared_limits --test sqlite_store` —
  21 passed, including the independent process opens and legacy migration.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 465 core
  tests, 187 desktop tests and Markdown validation passed on the second run.
  On the first run, the JSON-fixture desktop test
  `close_flushes_pending_typing_before_the_debounce_elapses` exceeded its
  deadline. It passed on the second run.
