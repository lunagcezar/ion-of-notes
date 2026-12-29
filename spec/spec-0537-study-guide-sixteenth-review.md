# Spec 537 - Sixteenth-review study guide chapter

## Purpose and scope

Add a teaching chapter to `docs/technical-study-guide.md` covering the
sixteenth-review correctness and measurement lessons for future contributors.

## Acceptance criteria

- Chapter 19 explains projection snapshot/marker provenance, authoritative
  collaboration generation advancement, candidate-state persistence and
  rejected-operation isolation, mandatory recovery/fail-closed behavior,
  bounded on-publish vs independently committed maintenance cleanup,
  deadline-bounded post-commit validation and equivalent/meaningful benchmark
  workloads.
- Each lesson links the relevant code, tests and specs (524-535) and gives a
  practical exercise.
- Markdown links/tables remain valid under `tests/docs.rs` checks.

## Design

Documentation-only addition before the quick file map in
`docs/technical-study-guide.md`.

## Verification

`cargo test --locked --test docs` and `scripts/powershell/check-docs.ps1`.

## Residual limitations

The study guide is explanatory; executable evidence remains the linked tests.
