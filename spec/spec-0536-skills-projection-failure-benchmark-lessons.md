# Spec 536 - Sixteenth-review lessons in reusable skills

## Purpose and scope

Capture the projection provenance, failed-operation isolation, deadline and
benchmark-equivalence lessons from the sixteenth deep code review in the
repository-owned skills so later work applies the same invariants.

## Acceptance criteria

- `distributed-systems-correctness/SKILL.md` gains lessons on projection
  provenance (same-transaction snapshot+markers), authoritative generation
  advancement, candidate-state persistence with recovery/fail-closed, bounded
  on-publish cleanup and independent maintenance batches, plus post-commit
  validation deadlines.
- `references/snapshot-consistency.md` and `references/lease-interleavings.md`
  contain actionable checklists for those rules.
- `performance-engineering/SKILL.md` and its `end-to-end-benchmarks.md` /
  `fixture-validation.md` references require separate warm/cold/
  peer-invalidated/recovery workloads, incremental vs full-state CRDT,
  >=20-sample nearest-rank p95, load counters and exact final-content
  assertions.
- `deep-code-review/SKILL.md` requires checking optimization equivalence,
  projection provenance and rejected-operation isolation through read,
  unrelated write and restart evidence.

## Design

Documentation-only changes under `.agents/skills/`; no production behavior
changes.

## Verification

Markdown link/table/Mermaid checks (`tests/docs.rs` and
`scripts/powershell/check-docs.ps1`) pass.

## Residual limitations

Skills are advisory guidance; enforcement remains in the integration suites and
review ledger.
