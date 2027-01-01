# Spec 0818: R31 ledger, ADR-031 re-evaluation and final gates

## Purpose and scope

Close the R31 batch with complete traceability and final verification. Record
R31-01 through R31-10 and roadmap specs 0795–0817 in the consolidated review
ledger, update current open findings, amend ADR-031's `ion-storage`
evaluation, add the R31 technical study-guide section, fix final-gate
regressions exposed by the full matrix, rebuild and physically revalidate the
final Android artifact from the clean spec commit, and run the complete final
gate suite without claiming unrun external checks.

## Evidence used

- Implemented and verified specs 0795–0817 (one local commit per spec).
- Full quality, all-targets, external PostgreSQL/Redis/Docker, real Restic,
  release benchmark, revision/traffic, SQLite contention and smoke-server
  evidence from this cycle.
- `docs/review-response.md`, `docs/review-findings.md`,
  `docs/technical-study-guide.md`, `docs/adr/adr-031-storage-ports-evaluation.md`,
  `docs/operations/packaging.md`.

## Acceptance criteria

- **Given** the consolidated ledger, **then** every R31 finding/roadmap item
  maps to a spec, status and concrete test/evidence.
- **Given** current open findings, **then** resolved R31 items are removed from
  residual open items while unrun Windows-native installation, independent
  cryptographic audit, full external rolling/recovery rehearsals and durable
  E2EE draft persistence remain explicit.
- **Given** ADR-031, **then** the R31 persistence/mutation-plan/conformance
  work is recorded while `ion-storage` remains deferred with stable criteria.
- **Given** the study guide, **then** a section explains R31 mechanisms,
  boundaries and exercises.
- **Given** full gates, **then** clippy/format/docs, core/desktop/all-targets,
  external services, Restic, benchmarks and server smoke pass; the final
  Android package is rebuilt from the clean spec commit and physically
  revalidated.

## Test scenarios

- `bash scripts/bash/quality.sh`
- `cargo test --all-targets --no-fail-fast`
- `bash scripts/bash/smoke-external.sh`
- `ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture --test-threads=1`
- `ION_OF_NOTES_PERF=1 cargo test --no-default-features --test revision_perf -- --nocapture --test-threads=1`
- `ION_OF_NOTES_CONTENTION_PERF=1 cargo test --no-default-features --test load concurrent_sqlite_incremental_writes_report_contention_tail -- --nocapture`
- `ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --no-default-features --test backup_restic restic_job_round_trips_with_a_real_repository_when_enabled -- --nocapture`
- `bash scripts/bash/smoke-server.sh --skip-build`
- `bash scripts/bash/package-android.sh --profile debug --abi arm64-v8a --output-dir dist/android-arm64-v8a`
- `bash scripts/bash/smoke-android-physical.sh --serial RXGL80HHHSP --apk dist/android-arm64-v8a/ion-of-notes.apk --output target/android/physical/r31-final --skip-build`

## Plan and task list

1. Fix final-gate regressions: synchronous full replacement must use the
   blocking persistence path so failure is reported; desktop full snapshot
   confirmation must adopt authoritative page edit revisions; resolve clippy
   and ADR-range gate findings.
2. Add R31 disposition, ledger row, review-findings summary, ADR-031 R31
   amendment, study-guide section, packaging refresh note and spec index/docs
   range updates.
3. Commit the single spec 0818 change, rebuild the Android package from that
   clean commit, rerun physical smoke and confirm traceable manifest.
4. Record executed gate evidence below and leave residual external checks
   explicit.

## Verification

- Final-gate corrections: `commit_edits` sends `CommitPlan::Replace` through
  synchronous `persist()` so `synchronous_workspace_replace_reports_a_failed_full_write`
  passes; `submit_editor_snapshot` adopts server-returned page `edit_revision`
  tokens after full snapshot acknowledgement so immediate close confirmation
  does not send stale tokens; clippy/doc gates fixed (`workspace_bundle`
  collapsible-if, worker collapsible-if, `tests/release` Display assertion,
  ADR range through 033, order merge HashSet dedupe).
- Green `bash scripts/bash/quality.sh`: core 825 passed, desktop 217 passed,
  1,042 total, docs links/Mermaid/tables all passed.
- Green `cargo test --all-targets --no-fail-fast`: 1,130 passed, 0 failed.
- Green external PostgreSQL/Redis/Docker smoke: postgres_store 4,
  multi_node_postgres 53, redis_limits 1, external-feature image built and
  `/ready`; `External PostgreSQL/Redis smoke passed.`
- Green release benchmark (`release_perf` 4 passed): 10,000-page remote
  incremental save request 1,049 B, confirmation 191,430 B vs workspace
  10,374,613 B, p50 19.757 ms/p95 20.915 ms; 10k-page mutation p50 13.316 ms/
  p95 13.629 ms.
- Green `revision_perf` 3 passed, contention 1 passed (100 pages, 4 threads,
  40 writes, 219.2 writes/s, p50 3.874 ms, p95 51.197 ms, max 67.743 ms),
  real Restic 1 passed, smoke-server `SMOKE PASSED`.
- Spec 0815 external/Android Redis+PostgreSQL failover evidence remains in
  `target/android-node/summary.json`; spec 0816 physical tablet evidence in
  `target/android/physical/r31/summary.json`.
- Post-commit final artifact refresh (spec 0818): package is rebuilt from the
  clean spec 0818 commit and physically revalidated; authoritative hashes are
  in `dist/android-arm64-v8a/manifest.json` and
  `target/android/physical/r31-final/summary.json` (earlier spec 0817 artifact
  remains historical evidence at commit `f4ad4d3e`).
- Residual unrun checks remain explicit: Windows native installation,
  independent third-party cryptographic audit, full external rolling-migration
  and recovery rehearsals beyond the executed Restic/Docker/Android Linux-node
  runs, and durable E2EE draft persistence.
