# Spec 245 — Reconcile the review, architecture and performance baseline

## Purpose and evidence

The project review identifies stale roadmap entries and a need for
repeatable measurements and security evidence. Specs 222 through 244
provide the implementation record.

## Acceptance and test plan

- Given a review item, when contributors consult the review response,
  then it links to the delivered work and identifies remaining gaps.
- Given a reader following the persistence documentation, then queued
  writes, acknowledged durable revisions and catalog recovery have
  distinct guarantees.
- Given an opt-in benchmark run, then reproducible workloads report
  timing without machine-sensitive assertions in the normal suite.
- Given the updated Markdown, then existing link, table and diagram
  checks pass.

Run the existing portable docs gate, both opt-in performance harnesses and
the normal suite. No executable startup wiring changes.

## Tasks

- [x] Measure the existing corpus and the preview and snapshot work.
- [x] Reconcile current architecture, review and roadmap records.
- [x] Record observed measurements and investigation budgets.
- [x] Run the full suite.
