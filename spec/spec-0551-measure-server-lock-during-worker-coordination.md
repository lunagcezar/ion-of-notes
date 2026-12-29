# Spec 551 - Measure server lock duration during worker coordination

## Purpose and scope

Address the performance follow-up from the seventeenth deep code review. Web,
webhook and digest workers call `claim_worker_job`, `renew_worker_job` and
`release_worker_job` while holding the shared `Mutex<WorkspaceServer>`. With
PostgreSQL these operations perform database I/O, so a blocked claim/renew or
bounded cleanup can delay unrelated HTTP requests. Add an opt-in diagnostic
benchmark that measures the server-lock hold directly, including a blocked
renewal with a competing waiter and contended cleanup.

## Acceptance criteria

- `tests/postgres_perf.rs::postgres_server_lock_hold_during_worker_coordination`
  is gated by `ION_OF_NOTES_POSTGRES_PERF=1` and the
  `ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=worker_lock` selector.
- It builds a real cluster-attached `WorkspaceServer` in the same
  `Arc<Mutex<WorkspaceServer>>` shape used by the web adapter and measures:
  - 20 healthy claim/renew/release server-lock holds and the combined cycle;
  - contended renewal while an independent connection holds the lease row lock,
    with a waiter thread measuring how long a request-style mutex acquisition
    blocks;
  - contended release cleanup under a locked lease row.
- The test asserts correctness (claim/renew/release succeed, waiter observes
  the held lock) without timing thresholds, so it remains a diagnostic rather
  than a flaky functional gate.
- The measured Windows test-profile results and the 5-second coordination
  residual are recorded in `docs/engineering/performance-roadmap.md` section 4.11 and the
  run command is documented.

## Design

The benchmark uses the existing `BenchmarkStore`, `workspace_fixture`,
`clustered_node` and `DatabaseRowLock` fixtures, adds `now_ms()` and prints one
structured `scenario=worker_lock` line with p50/p95 and contended hold values.
No production code changes are required; the measurement documents the current
mutex-hold behavior and the follow-up optimization boundary.

## Verification

The benchmark ran against the PostgreSQL 16.16 review container with
`ION_OF_NOTES_POSTGRES_PERF=1` and `ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=worker_lock`;
the default parity run skips it with an explicit SKIPPED line when the opt-in
flag is absent. `cargo check`, `cargo fmt --check` and the docs link/table
checks remain green.
