---
name: project-discovery
description: Turn an underspecified software or game idea into a scoped brief, acceptance criteria and milestones. Use before major product or platform choices.
---

# Discover the product

Read supplied requirements, examples, existing docs and constraints before asking. Extract the main actor, intended outcome and one concrete success path. For games describe player decisions, feedback and how a round ends. Separate required behavior from inspiration.

Record the following in the existing brief or a concise plan. Write a new file only when documentation or implementation is in scope.

| Decision | Capture |
| --- | --- |
| Intent | Primary user, problem, success criterion and explicit non-goals |
| Environment | Required OS and versions, input, offline use, distribution and device limits |
| State | What must survive exit, interrupted work, privacy and migration expectations |
| Experience | Accessibility, languages, visual references, failure and empty states |
| Constraints | Evidence permissions, asset ownership, dependencies, measurable budgets |
| Scope | Confirmed requirements, reversible assumptions and unresolved decisions |

Ask together only for missing decisions that materially change the product, authorization or irreversible work. Use reversible defaults elsewhere and state them. Avoid an exhaustive questionnaire.

Assign stable requirement IDs. For each, specify Given / When / Then behavior, target and verification. Sequence the smallest useful journey, recovery and platform risks before optional polish. Account for the full requested feature set. If implementation was requested, continue with [bootstrap](../project-bootstrap/SKILL.md) for new projects or [delivery](../project-sdd-workflow/SKILL.md) in existing ones. Pass the brief forward without repeating discovery.
