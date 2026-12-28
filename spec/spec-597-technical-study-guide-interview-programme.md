# Spec 597 — Technical study guide: learning levels, interviews and labs

> **2026-12-28 follow-up (spec 599):** the interview/job/portfolio framing was
> removed and the duplicate study-plan/reading-method/article lists were
> consolidated. The 18 questions remain as self-study topics under chapter 23.

## Scope and evidence

The user asked for a detailed update to `docs/technical-study-guide.md`
covering the topics from the career/learning response: professional growth
narrative, five learning levels, the 18 interview questions, independent lab
experiments, public evidence/articles, benchmark case study, dogfooding as
engineering experience, job targets and AI transparency, and the 12-week study
plan. The guide also needed to reflect the recent desktop SQLite default,
Cargo workspace domain crate and E2EE vault additions.

## Acceptance and tests

- Given a reader, then the guide contains the growth narrative, five learning
  levels, the full 18-question self-assessment with detailed answers grounded
  in repository files/tests, eight lab experiments and seven public-evidence
  article topics.
- Given the benchmark case study, then the guide explains the 3,134.60 ms →
  426.93 ms / 95.9% allocation improvement, why baseline COPY reuse caused it,
  fixture/row-change equivalence checks and its limits (host/profile,
  allocation vs resident memory, snapshot hydration, no cross-app claim).
- Given dogfooding, then the guide gives a seven-step incident-record template
  and links the operational runbook.
- Given career guidance, then job targets, honest AI-collaboration wording and
  the 12-week study plan are present.
- Given architecture changes, then the guide's persistence/browser sections and
  quick file map reflect SQLite default migration, the `ion-model` crate and
  the E2EE vault; a docs drift test guards the new sections.

## Plan

Append chapter 23 to the study guide, update stale default/browser/limits
statements and quick-map links, add the documentation drift test, record the
requirement/spec/changelog/index.
