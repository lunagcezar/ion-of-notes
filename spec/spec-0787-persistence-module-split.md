# Spec 0787: Split persistence coordination into admission, worker and recovery

## Purpose and scope

Close the persistence monolith architecture finding from R30. The 1,294-line
`src/server/persistence/mod.rs` is split by responsibility while preserving all
behavior: `admission.rs` owns write admission, health, flush/barrier APIs,
scheduling and full-document writes; `worker.rs` owns the bounded background
worker channel, jobs, queue accounting and drop/join lifecycle;
`recovery.rs` owns pending recovery context, barrier probes, durable reload,
compensation confirmation and failure recovery. `mod.rs` remains the facade,
ports and cluster-write coordinator, and `snapshots.rs` continues to own
transactional snapshot helpers.

## Evidence used

- R30 architecture finding: persistence admission, worker queue and recovery
  state lived together in one oversized module.
- `AGENTS.md` module tree and existing spec 0731/0751/0778 persistence tests.

## Acceptance criteria

- **Given** the persistence source layout, **then** admission, worker and
  recovery responsibilities live in separate child modules declared by
  `persistence/mod.rs`.
- **Given** async persistence, flush barriers, failure recovery, rejected
  snapshot recovery and cluster persistence, **then** behavior is unchanged.
- **Given** the documented module tree, **then** `AGENTS.md` and architecture
  docs list every new persistence module.
- **Given** visibility boundaries, **then** only server-visible admission and
  recovery entry points are broadened as required for the moved methods.

## Test scenarios

- `tests/architecture.rs::persistence_module_splits_admission_worker_recovery`
- Existing persistence, failure-matrix and cluster suites (84 tests) exercise
  admission, worker barriers, recovery, rejected snapshot retry and cluster
  durable writes.

## Plan and task list

1. Extract worker jobs/`AsyncPersist`/`enable_async_persistence` into
   `worker.rs`.
2. Extract admission/flush/scheduling/persist methods into `admission.rs` and
   recovery/reload methods into `recovery.rs`; adjust module visibility.
3. Add architecture guard, update module tree/docs, run persistence suites.

## Verification

- Green: `cargo check --all-targets --features desktop` clean; architecture
  guard passes; persistence/failure_matrix/cluster suites pass 84 tests with no
  behavior change.
