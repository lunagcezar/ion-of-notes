# Spec 522 - Technical study guide chapter on ownership timing, schema defaults and end-to-end measurement

## Purpose and scope

Add a focused fifteenth-review chapter to the technical study guide so future
maintainers learn the ownership-after-blocking-write, additive-default/trigger,
cursor discontinuity, projection reuse and measurement-level lessons with code
and test signposts.

## Acceptance criteria

- `docs/technical-study-guide.md` adds a chapter covering:
  - ownership expiry calculated at ownership-write execution and post-commit
    usable-lifetime validation for workspace and worker leases;
  - previous-version writers omitting new columns and how database defaults,
    repair migrations and event-insert triggers preserve semantics;
  - both event-cursor discontinuity directions and explicit reset/resubscribe;
  - coherent projection reuse with lightweight revision+markers and the
    alternating-node residual;
  - local adapter versus complete request measurement, benchmark fixture
    cardinality validation and component breakdowns.
- File map and reference pointers include the new PostgreSQL ownership module,
  specs 505-523 and current-open-findings anchor.
- Existing worked CRDT and cluster examples remain preserved.

## Verification

`scripts/powershell/check-docs.ps1` and `tests/docs.rs` pass.

## Residual limitations

- The guide records observed debug/benchmark findings; release budget tuning
  still belongs to the performance roadmap and benchmark workflow.
