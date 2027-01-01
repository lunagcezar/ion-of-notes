# Spec 0794: R30 ledger, ADR-031 amendment and residual record

## Purpose and scope

Close the R30 review batch with complete traceability. Record findings R30-01
through R30-11 and the roadmap hardening specs 0776–0793 in the consolidated
review response and findings documents, update current open findings and
ADR-031's storage decision amendment, and add the R30 teaching section to the
technical study guide. Preserve honest residual external checks rather than
claiming unrun validation.

## Evidence used

- Implemented and verified specs 0776–0793 (one local commit each).
- Full local quality gates, release benchmark results, real Restic drill and
  external PostgreSQL/Redis/Docker smoke evidence.
- `docs/review-response.md`, `docs/review-findings.md`, `docs/index.md`,
  `docs/adr/adr-031-storage-ports-evaluation.md`,
  `docs/technical-study-guide.md`.

## Acceptance criteria

- **Given** the consolidated review ledger, **then** every R30 finding maps to
  its spec, status and concrete evidence/test.
- **Given** current open findings, **then** resolved R30 findings are not left
  listed as open and external/unrun residual checks remain explicit (physical
  Android, Windows-native install, independent cryptographic audit, full
  rolling/recovery rehearsals beyond executed Restic/Docker runs, environments
  outside recorded host).
- **Given** ADR-031, **then** the persistence split and expanded conformance
  are recorded while `ion-storage` extraction remains deferred with stable
  criteria.
- **Given** the study guide, **then** an R30 section explains reconciliation,
  lifecycle/protection, persistence split and benchmark evidence.
- **Given** docs gates, **then** links, spec ranges, table columns and module
  tree documentation stay coherent.

## Test scenarios

- `cargo test --no-default-features --test docs`
- `bash scripts/bash/check-docs.sh`
- Full R30 quality/full desktop gates recorded in verification below.

## Plan and task list

1. Add R30 disposition, consolidated ledger row and residual current-open
   findings.
2. Append R30 findings, ADR-031 amendment, study-guide section and docs index
   recent-status update.
3. Run docs checks and final full gates, then commit.

## Verification

- Documented from executed R30 evidence: specs 0776–0793 committed
  individually; SQLite/core regressions, desktop tests, full release benchmark
  matrix, real Restic smoke, external PostgreSQL/Redis/Docker smoke and docs
  gates recorded in their specs/commits. Residual external items remain
  explicitly listed.
- Final gate corrections made during spec 0794: snapshot admission still
  returns `WouldBlock` during OutcomeUnknown before attempting rejected
  snapshot recovery; remote workspace confirmations use the v2 workspace
  endpoint; the E2EE plaintext-hiding fixture title includes non-base64
  characters to remove a probabilistic substring collision.
- Green final gates: `bash scripts/bash/quality.sh` (fmt, diff check, clippy
  default/no-default, core 810 passed, desktop selected 213 passed, 1,023 total
  core+desktop, docs checks); `cargo test --all-targets --no-fail-fast` (1,110
  passed, 0 failed); external smoke (multi_node_postgres 53, postgres_store 3,
  redis_limits 1, Docker image `/ready`); real Restic smoke 1 passed; full
  release benchmark matrix 3 passed; full revision/traffic/receipt harness 3
  passed.
