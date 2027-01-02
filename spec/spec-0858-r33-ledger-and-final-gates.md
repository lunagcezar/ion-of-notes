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

- Pre-registration gates passed: clippy `-D warnings`; `quality.sh` core 856,
  desktop 224, docs links/tables/Mermaid; all-targets previously exposed one
  E2EE restart regression now fixed and remote suite 83 passed; external
  PostgreSQL/Redis/Docker smoke passed; Restic smoke passed; release benchmark
  matrix 7 passed (numbers recorded below); revision/receipt matrix 3 passed;
  contention 197.1 writes/s p50 17.072 ms and independent writers 581.1
  writes/s p50 4.340 ms; headless server smoke passed; Docker multi-node
  rehearsal passed with maintenance/worker/prolonged-outage scenarios.
- Final clean-package physical/operational evidence and post-commit gates are
  recorded after the final commit below.
