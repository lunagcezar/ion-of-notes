# Spec 0838: R32 ledger, ADR-031 re-evaluation and publication criteria

## Purpose and scope

Close the R32 review batch with complete traceability. Record findings R32-01
through R32-08 and roadmap specs 0819–0837 in the review response, findings
ledger, current open findings, ADR-031 amendment and technical study guide;
bind final package validation evidence to exact artifact bytes; define
publication criteria; and run the complete final gate matrix without claiming
unrun external checks.

## Evidence used

- Implemented and verified specs 0819–0837 (one local commit per spec).
- Final clean-source package commit `dd460baecbcc4532ea3601406b36f37f465913f5`
  with physical and operational evidence bundle under `evidence/`.
- Final quality, all-targets, external PostgreSQL/Redis/Docker, Restic,
  benchmarks, revision/contention, server smoke and physical node rehearsals.

## Acceptance criteria

- **Given** the R32 ledger, **then** every finding maps to spec/status/evidence
  including reproduced critical regressions and operational evidence.
- **Given** current open findings, **then** resolved R32 items are removed while
  Windows native installation, independent cryptographic audit, further
  full external rolling/recovery drills and future historical-manual Android
  RC repeat remain explicit.
- **Given** ADR-031, **then** R32 persistence/confirmation/validation contracts
  and extraction preconditions are recorded while `ion-storage` remains
  deferred.
- **Given** publication criteria, **then** stable release requires passing
  gates, clean source commit, artifact hash match, physical/operational
  evidence bound to packaged bytes, and independent audit/Windows checks
  disclosed where unrun.
- **Given** the study guide, **then** an R32 section explains mechanisms,
  limits and exercises.
- **Given** final gates, **then** fmt/clippy/docs, core/desktop/all-targets,
  external services, Restic, benchmarks, server smoke and evidence
  verification pass.

## Test scenarios

- `bash scripts/bash/quality.sh`
- `cargo test --all-targets --no-fail-fast`
- `bash scripts/bash/smoke-external.sh`
- `ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture --test-threads=1`
- `ION_OF_NOTES_PERF=1 cargo test --no-default-features --test revision_perf -- --nocapture --test-threads=1`
- `ION_OF_NOTES_CONTENTION_PERF=1 cargo test --no-default-features --test load concurrent_sqlite_incremental_writes_report_contention_tail -- --nocapture`
- `ION_OF_NOTES_INDEPENDENT_WRITER_PERF=1 ... independent_sqlite_servers_report_writer_contention`
- `ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --no-default-features --test backup_restic restic_job_round_trips_with_a_real_repository_when_enabled -- --nocapture`
- `bash scripts/bash/smoke-server.sh --skip-build`
- `python3 scripts/package_manifest.py verify --out dist/android-arm64-v8a --archive dist/ion-of-notes-0.1.0-android-arm64-v8a-debug.tar.gz --evidence <final-bundle>`

## Plan and task list

1. Update R32 ledger/current findings/ADR-031/study guide and docs records.
2. Commit evidence bundle and final R32 docs.
3. Run complete final gate matrix and record exact results below.

## Verification

- Final clean code commit: `f5265665304fa1d23295380dc3d735e8a3ce1f33` (spec 0837
  amended with final-gate clippy fixes; spec 0838 changes docs/evidence only).
- Green `bash scripts/bash/quality.sh`: core 843 passed, desktop 223 passed,
  1,066 total, docs links/Mermaid/tables passed.
- Green `cargo test --all-targets --no-fail-fast`: 1,156 passed, 0 failed.
- Green external PostgreSQL/Redis/Docker smoke: postgres_store 6,
  multi_node_postgres 53, redis_limits 2, external image `/ready`; final
  `External PostgreSQL/Redis smoke passed.`
- Green release benchmark (`release_perf` 4 passed): remote 10,001 pages/10
  mutations request 1,049 B, confirmation 193,217 B vs workspace 10,408,492 B,
  fallback_rate 0.000, serialize 0.006 ms, patch p50/p95 16.892/18.159 ms,
  confirmation 7.967/8.748 ms, reconstruct 25.990/26.679 ms, full validation
  102.672 ms, total p50/p95/p99 24.567/26.992/26.992 ms; 10k incremental
  mutation p50 15.810/p95 16.117 ms.
- Green `revision_perf` 3 passed; shared-mutex contention 1 passed (100 pages,
  4 threads, 40 writes, 190.41 ms, 210.1 writes/s, p50 4.412 ms, p95 57.395 ms,
  max 71.613 ms); independent-writer contention 1 passed (20 pages, 4 threads,
  12 writes, 31.24 ms, 384.1 writes/s, p50 2.151 ms, p95 5.460 ms, max
  20.313 ms); real Restic 1 passed; smoke-server `SMOKE PASSED`.
- Final package built from clean source commit:
  APK `117f7f761850f9b4632ef9c2f8c027c123364405514061e784115ee6dcae4486`
  (313,795,041 bytes), Android server
  `9a208b3aa141d28df336592609be0a79f0e0e156e0c255a5af6d035545fc1ba1`
  (178,787,696 bytes), archive
  `22ac7304dd799b132d98c7c39659529bd460f7c593e9bf266895968569741813`;
  Linux node rehearsal binary
  `3c9a41ff45ba669146c50463d613d32abda7d403956b32d5aa593d7a05093696`.
- Physical `SM-X230` (`RXGL80HHHSP`, API 37) R32 APK run passed clean install,
  first frame, process alive, clean logcat, background/resume, rotation
  survival and force-stop relaunch (`target/android/physical/r32-final/`).
- Linux+Android PostgreSQL/Redis rehearsal passed all cross-node/CRDT/media,
  both offline/restart directions and shared 10-request/6-second Redis quota
  (6 Linux + 4 Android accepted, both nodes 429 `rate_limited`, next window
  accepted), with three preserved panic-free logs per node
  (`target/android-node-r32-final/`).
- Evidence bundle
  `evidence/f5265665304fa1d23295380dc3d735e8a3ce1f33/117f7f761850f9b4632ef9c2f8c027c123364405514061e784115ee6dcae4486/`
  contains manifest/runtime/summary/logs/checksums; package verification with
  `--evidence` reported `validated packaged components:
  android-client-apk, android-server-node`; Linux node hash recorded as
  observed external runtime component.
- Residual unrun checks remain explicit: Windows native installation,
  independent third-party cryptographic audit, full external rolling/recovery
  drills beyond the executed Restic/Docker/Linux+Android runs, repeat of the
  historical manual Android interaction rows on a future release candidate,
  and environments outside the recorded host.
