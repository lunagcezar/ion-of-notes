# Spec 0858: R33 ledger, ADR-031 amendment and final gates

## Purpose and scope

Close the R33 review batch with complete traceability. Record findings
R33-01 through R33-10 and roadmap specs 0839–0857 in the review response and
findings ledger, amend ADR-031, add the technical study-guide section, bind
final package/operational evidence to exact artifact bytes, and run the full
final gate matrix after the last commit without claiming unrun external checks.
This commit also carries the final-gate fixes discovered by the full suite:
clippy-required `io::Error::other` and documented `too_many_arguments` allow;
one-shot E2EE pending-copy lookup now waits until catalog pages are loaded so
restart recovery is not consumed on an empty catalog; and the E2EE frame
benchmark default block sizes stay within the 500 KB encrypted-page request
limit.

## Evidence used

- Implemented and verified specs 0839–0857 (one local commit per spec).
- Final package from the clean final-code commit, physical SM-X230
  edit/recovery/conflict protocol, Docker two-node maintenance/worker/prolonged
  outage rehearsal, and all final gates.

## Acceptance criteria

- **Given** R33 ledger docs, **then** every finding maps to spec/status/evidence
  and current open findings only list explicit residual gaps.
- **Given** final package evidence, **then** manifest/archive/APK/server hashes
  and sanitized physical/operational logs are bound under the final commit and
  `package_manifest verify --evidence` reports validated components.
- **Given** final gates, **then** fmt/clippy/docs, core/desktop/all-targets,
  external PostgreSQL/Redis, Restic, benchmarks/contention, server smoke,
  physical Android and multi-node rehearsal pass or are disclosed as unrun.
- **Given** prior R32 history, **then** removal of raw evidence does not silently
  rewrite history; explicit authorization remains required for any history
  rewrite.

## Test scenarios

- `bash scripts/bash/quality.sh`
- `cargo test --all-targets --no-fail-fast`
- `bash scripts/bash/smoke-external.sh`
- `ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture --test-threads=1`
- `ION_OF_NOTES_PERF=1 cargo test --no-default-features --test revision_perf -- --nocapture --test-threads=1`
- contention and independent-writer `tests/load.rs` opt-in runs
- `ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --no-default-features --test backup_restic restic_job_round_trips_with_a_real_repository_when_enabled -- --nocapture`
- `bash scripts/bash/smoke-server.sh`
- physical protocol + lifecycle smoke + operational package rehearsal and
  `python3 scripts/package_manifest.py verify --out dist/android-arm64-v8a --archive ... --evidence ...`

## Plan and task list

1. Update R33 ledger, current findings, ADR-031, study guide and docs index.
2. Apply final-gate clippy/E2EE lookup/benchmark-fixture fixes and run pre-gate
   verification.
3. Commit final code/docs, build clean package, run physical/operational
   evidence, bind sanitized evidence and record final results.
4. Run post-commit quality/all-targets/whitespace gates after the final commit.

## Verification

- Final-gate fixes included here: `io::Error::other` and documented
  `too_many_arguments` allow in `src/e2ee.rs`; pending E2EE conflict-copy lookup
  waits until catalog pages are loaded so the one-shot lookup is not consumed
  on an empty catalog; E2EE frame benchmark defaults are 100/250/500 blocks
  within the 500 KB encrypted-page request limit; operational evidence strips
  device serials; physical edit protocol hides a resumed IME before locating
  the page paragraph.
- Clean final package source commit:
  `118b1b1a57e2b29416415950ceafeaf03cd1a56f` (`source_dirty=false`).
  APK `9cf2f480cf0513f525ae69dd0547e8c9e51cceacd39128036d119e3fa56199b7`
  (315,044,321 bytes); Android server
  `21c0ed51e9ca4ddf6d8cf6716f714a97f3fa98c6d26e140e8d02aaa0d6600864`
  (179,218,296 bytes); archive
  `b8bced087aba75909049f3ed6fd62051f57a9c8585466fd76d71009d567a86d0`;
  Linux rehearsal node `72adcd101126aa1d5f7ed7559d2a1ba7a8e353083188c7fdd9df9977527bbf21`
  (observed external component).
- Final evidence run
  `evidence/118b1b1a57e2b29416415950ceafeaf03cd1a56f/9cf2f480cf0513f525ae69dd0547e8c9e51cceacd39128036d119e3fa56199b7/r33-final/`
  (protocol v1, atomic run staging): manifest, runtime, sanitized summary,
  physical/operational logs, lifecycle screenshots, sanitized edit-protocol
  summary and checksums; no serial/absolute host paths or trailing whitespace.
  `package_manifest.py verify --evidence` reports validated components
  `android-client-apk` and `android-server-node`.
- Physical SM-X230 (`RXGL80HHHSP`, API 37): lifecycle protocol run
  `target/android/physical/r33-final/` passed clean install, first frame,
  process alive, clean logcat, background/resume, rotation and cold
  force-stop. R33 edit/recovery/conflict protocol run
  `target/android/physical/r33-final-edit/` passed clean install, remembered
  server session, immediate force-stop pending edit, background/resume,
  offline queued edit, remote concurrent edit, server/UI merge and final
  relaunch (12 checks, `logcat_clean=true`).
- Linux + Android PostgreSQL/Redis operational run
  `target/android-node-r33-final/` passed all 13 scenarios (cross-node
  auth/pages/CRDT/media, both offline/restart directions, Redis shared rate
  store/quota, real client failover) with three preserved panic-free logs per
  node. Docker two-node maintenance/prolonged-outage rehearsal
  (`target/multi-node/summary.json`, 2027-01-02, PostgreSQL 16.16, Redis
  7.4.12) passed including `maintenance-recovery`, `worker-recovery`
  (generation 43) and `prolonged-outage` (4 s full-cluster stop).
- Release benchmark matrix `ION_OF_NOTES_RELEASE_PERF=1 ... release_perf`:
  7 passed. E2EE editor frames 100/250/500 blocks steady p50
  1.99/2.11/2.47 ms (p95 2.46/2.83/2.79, first frame 5.63/7.20/9.88 ms);
  accumulated confirmations 1/10/50/200 mutations: 13,927/23,382/65,622/
  224,826 bytes vs ~518 KB workspace (ratio 0.027/0.045/0.127/0.434),
  confirmation 0.701/0.590/1.179/2.251 ms, reconstruction 1.074/1.206/1.115/
  0.866 ms, fallback 0; large subtree 100/500/1000 pages trash
  1.41/3.88/9.01 ms, restore 1.37/4.31/12.41 ms, move 0.90/2.22/4.25 ms,
  delete 0.67/1.21/2.16 ms; existing AccessKit projection, conflict/E2EE/MLS,
  10k incremental mutation, 10k-page remote save (request 1,049 B,
  confirmation 193,217 B vs 10,408,492 B workspace, p50 23.116 ms/p95 23.437)
  and legacy fixture runs also passed.
- Revision benchmark matrix 3 passed (snapshot digest p50 3.13/30.78/290.32 ms
  for 100/1000/10000 pages; receipt 10/100/1000 elapsed 0.53/9.00/51.84 ms;
  remote traffic patch 10.75/40.29/320.21 ms). SQLite contention 197.1
  writes/s p50 17.072/p95 42.286/max 44.376 ms; independent writers 581.1
  writes/s p50 4.340/p95 7.500/max 7.944 ms. Real Restic smoke and headless
  server smoke passed.
- External PostgreSQL/Redis/Docker smoke passed: 54 multi-node PostgreSQL
  tests, 6 postgres_store tests, 2 redis_limits tests and external image
  `/ready`.
- Pre-commit final gates passed: `quality.sh` (fmt/clippy -D warnings, core 856,
  desktop 224, 1,080 total, links/Mermaid/tables); `cargo test --all-targets
  --no-fail-fast` 1,172 passed; committed-range whitespace check currently
  passes. Final post-commit quality/all-targets/whitespace validation was run
  after the final ledger/evidence commit and is recorded in the completion
  response.
