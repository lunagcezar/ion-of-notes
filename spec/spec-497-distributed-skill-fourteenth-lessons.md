# Spec 497 - Extend distributed-correctness and review skills with fourteenth lessons

## Purpose and scope

Address R14-12 skill guidance transfer (roadmap 501): extend the portable
distributed-systems-correctness skill and deep-code-review workflow with the
lessons from combined-guarantee failures and intermittent tests observed in the
fourteenth review.

## Acceptance criteria

- The skill covers migration of unfinished operations, post-blocking time
  validation, multiple writers in one ownership period, initialization against
  an active system, separating success from timely completion, controlled test
  interleavings and bounded durable-identity retention.
- The skill workflow explicitly requires combining adjacent guarantees and
  exercising real adapters/HTTP paths where a migration or flush interacts with
  pending work.
- Deep-code-review guidance requires checking combinations of guarantees and
  rejects intermittent tests whose time advances with frame count or depends
  on thread scheduling without explicit clocks/barriers/diagnostics.
- `python .agents/skills/project-bootstrap/scripts/check_skills.py` passes.

## Implementation

- `.agents/skills/distributed-systems-correctness/SKILL.md`: added
  sections A-G under "Ownership, time and migration lessons" and expanded the
  workflow checklist (combined-guarantee regression patterns).
- `.agents/skills/deep-code-review/SKILL.md`: added guidance to review
  combinations of guarantees and demand explicit test clocks, barriers,
  database locks and diagnostic reasons for intermittent failures.

## Verification

- `python .agents/skills/project-bootstrap/scripts/check_skills.py`:
  `Skill names, descriptions and local references passed.`

## Remaining limitations

- Repository-owned skills are instructions for agents; adherence is reviewed
  through the ledger/spec workflow rather than enforced by the skill checker.
