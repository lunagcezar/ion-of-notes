# Spec 599 — Streamline the technical study guide

## Scope and evidence

The study guide gained chapter 23 in spec 597 alongside an older chapter 14,
leaving duplicate study plans, reading methods and article-topic lists. The
career/interview framing is not needed: the useful content is the topic list,
answers, experiments and study plan. The guide should also match the removal
of legacy desktop JSON migration from spec 598.

## Acceptance and tests

- Given the guide, then chapter 23 contains the five learning levels, 18 study
  questions with repository-grounded answers, independent experiments, writing
  topics, benchmark case study, dogfooding incident template, AI-assisted study
  method and one consolidated 12-week plan.
- Given the guide, then duplicate chapter-14 plan/reading-method/article lists
  are removed and chapter 14 points to the consolidated plan; no explicit
  interview, job-target or portfolio framing remains.
- Given the desktop persistence explanation, then the guide says fresh SQLite
  profiles seed directly and does not claim legacy desktop JSON migration or
  `.pre-sqlite.bak` backups.
- Given documentation drift, then `tests/docs.rs` verifies required technical
  content and rejects interview/job-target framing in the guide.

## Plan

Rewrite chapter 23 with neutral technical framing, consolidate unique items
from the old eight-week section 14 plan into the 12-week plan, replace section
14 with a pointer, update quick-map links and architecture notes, update the
docs test, and record requirements/changelog/spec index.
