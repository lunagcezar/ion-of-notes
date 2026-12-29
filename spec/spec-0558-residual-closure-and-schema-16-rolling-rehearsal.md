# Spec 558 - Residual closure, schema 6→16 rolling rehearsal and documentation reconciliation

## Purpose and scope

Close the residual items recorded by the seventeenth review: move worker lease
coordination outside the shared server mutex (spec 555), persist deferred
ownership cleanup across restart (spec 556), run periodic resumable background
maintenance (spec 557), and record the schema 6→16 Docker rolling migration
rehearsal with updated schema v16 documentation, ledger, study guide and docs
completeness tests.

## Acceptance criteria

- `scripts/powershell/smoke-rolling-migration.ps1` is executed against the committed
  current tree (`850af42`) and passes upgrading two schema-v6 nodes to schema
  v16, including legacy/late pending-publication recovery, mixed-version
  writes/media/CRDT, blocked-write-during-replacement rollback and the old
  image fail-closed guard; the artifact is
  `target/rolling-migration/summary.json` (ignored build output).
- `docs/review-response.md` updates current open findings, the seventeenth
  review section and consolidated ledger row 17 to record the closed residuals
  and the recorded schema 6→16 rehearsal (`850af42`, PostgreSQL 16.16, Redis
  7.4.12).
- `docs/index.md`, `spec/README.md`, `docs/operations/multi-node.md`, `docs/operations/deployment.md`,
  `docs/testing.md`, `docs/backlog.md`, `docs/adr/adr-026-publication-identity-retention.md`,
  `docs/architecture.md`, `docs/requirements.md` and `AGENTS.md` reconcile
  current schema v16, 49 required PostgreSQL scenarios, periodic background
  maintenance, durable deferred cleanup and the latest recorded Docker
  rehearsal while preserving earlier 6→11 and 6→14 evidence as dated history.
- `docs/technical-study-guide.md` adds chapter 21 explaining lock-free worker
  lease coordination, durable deferred compensation, periodic resumable
  maintenance and the recorded schema 6→16 rehearsal, with a quick-map entry
  and exercise.
- `tests/docs.rs` updates the seventeenth-review assertions and adds
  completeness coverage for specs 555-558, schema v16, 49 PG scenarios,
  recorded rehearsal commit/artifact and study-guide chapter 21.
- Core/desktop/default gates, clippy matrices, required PostgreSQL/Redis
  suites and the docs/whitespace gates pass after reconciliation.

## Design

No additional production behavior beyond specs 555-557; this spec runs the
operational Docker rehearsal and reconciles documentation, ledger, study
material and automated docs checks.

## Verification

`pwsh -File scripts/powershell/smoke-rolling-migration.ps1` passed on 2026-12-27 with
schema 6→16 (`target/rolling-migration/summary.json`). Full gate results are
recorded in the commit verification output.

## Residual limitations

Physical Android device/IME/accessibility checks, alternating-node complete
snapshot reloads, full-scope COPY serialization, single-generation CRDT copy
and history compaction, and opt-in larger benchmark reruns remain explicitly
tracked.
