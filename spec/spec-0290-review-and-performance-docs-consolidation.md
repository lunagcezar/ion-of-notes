# Spec 290 — Consolidate review history and performance results

## Purpose and evidence

Review finding R4-12 identified duplicated out-of-order benchmark sections in
`docs/engineering/performance-roadmap.md` and four review rounds spread across historical
tables without one place that clearly distinguishes fixed, mitigated and
deferred findings.

## Acceptance criteria

- Given the performance roadmap, then it follows the agreed structure:
  objectives, budgets, methodology, current results, historical results,
  known bottlenecks, future investigations and out of scope.
- Given historical measurements, then they remain available with their spec,
  commit, configuration and environment.
- Given the consolidated review ledger in `docs/review-response.md`, then it
  lists each fourth-round finding with ID, round, severity, status, spec,
  evidence, commit and residual risk, and summarizes earlier rounds.
- Given Markdown checks, then links, tables and Mermaid blocks remain valid.

## Test scenarios

Run `tests/docs.rs` alongside the default suite after reorganizing the
roadmap and appending the consolidated ledger and resolution notes.

## Plan

- [x] Observe out-of-order performance sections and scattered finding tables.
- [x] Reorganize the performance roadmap and preserve all measurements.
- [x] Add the consolidated review ledger and fourth-round resolution note.
- [x] Run documentation and default test gates.

The documentation gate and the default Cargo suite passed.
