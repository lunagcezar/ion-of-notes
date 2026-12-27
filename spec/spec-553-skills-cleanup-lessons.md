# Spec 553 - Record cleanup, identity and test-gate lessons in project skills

## Purpose and scope

Carry the seventeenth-review lessons into the reusable project skills so future
distributed features and reviews apply them before a defect is repeated:
operation-level compensation identity inside a generation, bounded and
classified cleanup with deferred recovery, paged/budgeted maintenance discovery,
property-specific deadline tests, retained failed-gate logs and committed-range
whitespace checks, plus modularized opt-in suites and lock-hold measurement.

## Acceptance criteria

- `.agents/skills/distributed-systems-correctness/SKILL.md` adds lessons:
  - Q - compensation matches the exact operation identity, not only the
    generation, with additive rolling-compatible columns and inert stale
    compensation tests.
  - R - cleanup has its own bounded budget, classified outcome, metrics,
    preserved primary error and token-specific bounded deferred recovery with
    TTL fallback.
  - S - maintenance uses deterministic keyset workspace discovery with
    independent row/workspace/batch/time budgets, resumable progress and
    fresh/protected/backlog/contention tests.
  - Workflow updates cover split timing assertions, retained gate diagnostics,
    committed-range whitespace, modular integration suites and opt-in
    lock-hold benchmarks.
- `references/lease-interleavings.md` gains a concrete checklist for renewal
  revisions, bounded/deferred cleanup, split deadline properties and paged
  maintenance budgets.
- `references/snapshot-consistency.md` requires paged eligible-workspace
  discovery and independent maintenance budgets instead of full workspace
  materialization.
- `.agents/skills/deep-code-review/SKILL.md` directs reviewers to inspect
  compensation identity, bounded cleanup/deferred recovery, maintenance
  termination, retained failed-gate logs, committed-range whitespace checks and
  blanket timing tolerances.

## Design

Portable skill documentation change; no production code changes. Lessons are
written as general checks with concrete reference examples from this project.

## Verification

The portable skill check (`python .agents/skills/project-bootstrap/scripts/check_skills.py`)
and Markdown/docs tests pass.
