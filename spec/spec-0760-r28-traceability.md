# Spec 0760: R28 disposition, contract documentation and traceability

## Purpose and scope

Record R28 findings R28-01 through R28-08 against specs 0754–0759, align
internal spec references and update the public contract documentation for
revision-guarded workspace replacement, snapshot submission identity and
replayed/historical client responses. Keep earlier dated review ledgers and
external/deferred verification scope explicit.

## Evidence used

- R28 review findings and the regressions in specs 0754–0759.
- `src/server/usecases/workspace.rs`, `crates/ion-model/src/dto/file.rs`,
  `docs/api-contract.md`, `docs/review-response.md` and the spec catalog.

## Acceptance criteria

- **Given** the review ledger, **then** every R28 finding maps to its
  implemented spec and observable regression evidence.
- **Given** source comments and API documentation, **then** the snapshot
  submission reference points to spec 0751 and `FileUpload.completed` points to
  spec 0752; workspace replacement and replay documentation matches the
  implemented revision/identity behavior.
- **Given** documentation checks, **then** links, tables, spec ranges and the
  latest-indexed-spec assertions are consistent through spec 0760.
- **Given** external services and deferred architecture work, **then** they
  remain explicitly listed without claiming unexecuted verification.

## Test scenarios

- `cargo test --test docs`
- `bash scripts/bash/check-docs.sh`
- Full local quality gate (`bash scripts/bash/quality.sh`) including core and
  desktop tests, clippy and formatting.

## Plan and task list

1. Add R28 disposition rows and update the current-findings pointer.
2. Correct stale internal spec references; update API contract documentation
   and spec/requirements/index/status ranges.
3. Run the final R28 local gate, record verification and commit locally.

## Verification

- Green: `bash scripts/bash/quality.sh` (fmt, committed-range whitespace,
  desktop/core clippy, 787 core tests, 210 selected desktop tests and all
  documentation checks) passed; `cargo test --all-targets --features desktop`
  passed all 1,081 executed tests; `bash scripts/bash/smoke-server.sh` passed
  the headless release build/HTTP restart smoke; `cargo test --all-targets
  --no-default-features --features postgres,redis --no-run` compiled the
  optional adapters.
- R28-01..08 are recorded in `docs/review-response.md` and every spec
  0754–0760 is indexed as implemented.
- Not executed in this environment: live PostgreSQL/Redis/Docker/Restic
  restore rehearsals, physical Android/Windows release checks and independent
  cryptographic audit. Incremental structural commands replacing ordinary full
  snapshots remain deferred architecture work.
