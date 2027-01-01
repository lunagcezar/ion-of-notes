# Spec 0775: R29 disposition, guarantees and ion-storage re-evaluation

## Purpose and scope

Record R29-01 through R29-08 against specs 0761–0774, document the four
durable guarantees (revision/content correspondence, receipt/effect atomicity,
attachment identity, recoverable projection), preserve external/deferred scope
and re-evaluate `ion-storage` extraction after the persistence module split.

## Evidence used

- R29 review report, implemented specs 0761–0774 and verification logs.
- ADR-031 storage decision.

## Acceptance criteria

- **Given** the review ledger, **then** every R29 finding maps to its spec and
  regression evidence.
- **Given** architecture docs, **then** the four guarantees and persistence
  module split are documented; `ion-storage` extraction remains deferred with
  explicit criteria.
- **Given** docs checks, **then** links, tables and spec range through 0775
  pass.
- **Given** external checks, **then** run vs unrun checks are distinguished.

## Test scenarios

- `cargo test --test docs`
- `bash scripts/bash/check-docs.sh`
- Full local quality gate.

## Plan and task list

1. Add R29 disposition rows and current-findings pointer.
2. Update requirements/changelog/index/spec catalog/API contract/architecture/
   security/performance roadmap and ADR-031 amendment.
3. Run final R29 gate and commit locally.

## Verification

- Green: `bash scripts/bash/quality.sh` passed (fmt, whitespace, desktop/core
  clippy, 800 core tests, 211 selected desktop tests and documentation checks).
- Green: full desktop test matrix (`cargo test --all-targets --features
  desktop`) passed 1,097 tests with zero failures; R28/R29 targeted
  regressions included.
- Green: `bash scripts/bash/smoke-external.sh` passed PostgreSQL/Redis adapters,
  multi-node tests, external Docker image build and `/ready`.
- Green: real Restic backup/verify drill passed; reduced release E2EE/MLS
  benchmark and debug revision/traffic benchmark ran with recorded outputs.
- Unexecuted/remaining: full default-size release benchmark and desktop
  AccessKit release run, 10,000-page snapshot benchmark rerun, new Android
  APK build/physical validation, Windows native install, and independent
  cryptographic audit. Persistent encrypted conflict drafts, shared E2EE
  editor lifecycle, incremental structural convergence beyond the added
  duplicate/reorder/trash/restore commands and further `ion-storage` extraction
  remain deferred backlog.
