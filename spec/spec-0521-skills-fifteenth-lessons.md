# Spec 521 - Extend correctness, performance and review skills with fifteenth lessons

## Purpose and scope

Transfer the fifteenth-review engineering lessons into existing repository
skills and reusable reference checklists without creating new skills solely for
coverage.

## Acceptance criteria

- `distributed-systems-correctness` adds lessons for:
  - ownership validity surviving every blocking operation after time sampling;
  - testing previous writers against new database defaults/triggers;
  - combining mixed-version operation with retention and interrupted
    publication;
  - testing both sequence-discontinuity directions;
  - distinguishing operationally rehearsed schema versions from integration
    verification.
  - Adds local references `references/lease-interleavings.md`,
    `references/migration-compatibility.md` and `references/snapshot-consistency.md`.
- `performance-engineering` adds measurement levels (algorithm, adapter,
  application service, transport, user experience), fixture-cardinality
  validation, component-vs-complete-operation checks and component phase
  breakdown discipline; adds `references/fixture-validation.md` and
  `references/end-to-end-benchmarks.md`.
- `deep-code-review` requires checking whether an optimized component remains
  dominant in the complete operation and what work happens immediately before
  and after it.
- Skill checker validates names, descriptions and local references.

## Verification

`python .agents/skills/project-bootstrap/scripts/check_skills.py` passes.

## Residual limitations

- References are concise field checklists, not executable test harnesses.
