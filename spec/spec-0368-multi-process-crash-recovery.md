# Spec 368 - Multi-process crash recovery and concurrent writer suite

Exercise real operating-system processes sharing one SQLite database (and,
where relevant, workspace/auth/collab files) under crashes and restarts before
any multi-node work. Prove committed durability, rollback of interrupted work,
concurrent startup/migration safety and absence of corruption.

## Purpose and scope

- Add a test harness that launches independent server/store processes (child
  test helper binaries or a small test-only example) against the same SQLite
  file, plus a helper to terminate a process abruptly (crash) during a write
  workload.
- Scenarios: concurrent readers/writers, write transaction interrupted by kill,
  restart after crash with WAL/SHM present, concurrent startup/migration (with
  spec 365), snapshot integrity (workspace + collab/auth), session/history
  durability, busy-timeout behavior and no lost committed acknowledgment.
- Verify that operations acknowledged before crash are present after restart;
  operations not acknowledged are either absent or complete atomically (never
  partial); no panic/unwrap/poisoned lock path corrupts state.
- Make the suite runnable locally without Docker (SQLite) and opt-in if slow;
  document how it complements `tests/load.rs`/`tests/shared_limits.rs`.
- Out of scope: multi-node coordination/fan-out, network partitions, PostgreSQL
  failover/cluster crash tests, hardware power-loss guarantees beyond SQLite
  semantics.

## Evidence

- `tests/load.rs` measures latency under contention in-process; spec 129 added
  concurrent SQLite connection busy-timeout tests; `docs/engineering/performance-roadmap.md`
  §7 explicitly says "Add multi-process crash recovery tests before multi-node
  work".
- SQLite store uses WAL/transactions; `SnapshotStore` commits workspace/collab
  together (spec 074); migrations will be versioned in spec 365.
- No current test kills an OS process mid-write.

## Acceptance criteria

- Given a child process performing acknowledged writes, when it is killed
  abruptly before a subsequent write/while a transaction is open, then after
  restart all acknowledged writes are present, no partially committed snapshot
  exists and the database passes integrity checks.
- Given multiple OS processes connect to the same SQLite database concurrently,
  when they read/write/snapshot, then transactions serialize safely with
  busy-timeout retry/error behavior, no file corruption occurs and invariants
  (page tree, history versions, auth sessions) hold after all exit.
- Given two processes cold-start against the same fresh database, when they
  migrate concurrently, then schema reaches the same version without race
  errors or duplicate rows.
- Given a kill during a snapshot spanning workspace and collab/auth tables,
  then after restart the durable state matches one complete commit (no mixed
  half-snapshot) and reopening succeeds.
- Given a crash leaves WAL/SHM or a stale lock file, when a new process starts,
  then it recovers/opens correctly without manual cleanup.
- Given the harness, when it runs in the documented mode, then it is
  deterministic (unique temp dirs, bounded retries/timeouts, no wall-clock
  assertions) and leaves no child process behind on pass/fail.
- Given failure modes, test timeouts terminate children and report actionable
  diagnostics (exit status, stderr, last acknowledged sequence).

## Test scenarios (written before implementation)

1. New integration test target (e.g. `tests/crash_recovery.rs`) spawning helper
   processes: acknowledged-writes-then-kill, kill-during-transaction, concurrent
   readers/writers, concurrent cold migration, WAL-leftover reopen.
2. Existing `tests/sqlite_store.rs`/`tests/persistence.rs`/`tests/shared_limits.rs`
   remain green; helper code lives in `tests/common` or a dedicated test helper
   binary, not production code.
3. Integrity assertions using SQLite integrity checks and model invariants
   after reopen.
4. Optional stress repetitions controlled by env var, with deterministic
   failure checks in CI.

## Design

- Introduce a minimal test helper binary (for example under `tests/` examples
  or a `[[test]]` harness that re-executes itself with an env flag) that opens
  the real store, performs scripted operations and prints acknowledged sequence
  numbers; avoid reimplementing store logic in the test.
- Coordinate via files/pipes/exit codes; use bounded timeouts and kill both
  success/failure paths. Keep temp databases unique and cleaned up.
- Document commands and CI time budget in `docs/testing.md`; note this is the
  prerequisite for multi-node specs.

## Plan

- [ ] Add failing child-process crash/concurrency tests.
- [ ] Implement the test helper and deterministic synchronization.
- [ ] Validate behavior against migrations/snapshots; fix any surfaced store
  bugs in dedicated commits if discovered.
- [ ] Document test command and run full core gate.

## Verification

- Crash/concurrency suite passes repeatedly without flakiness or leftover
  processes; integrity and invariant checks hold after every scenario; default
  gate remains fast/bounded and docs describe opt-in/stress modes.
