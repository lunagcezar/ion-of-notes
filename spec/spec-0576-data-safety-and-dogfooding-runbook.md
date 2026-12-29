# Spec 576 — Data safety and dogfooding runbook

## Scope and evidence

The audit recommended dogfooding with a conlang workspace while protecting
months of work. The server already ships complete SQLite-plus-uploads workspace
bundles, restore verification and the production backup profile, but there was
no single runbook tying single-node setup, fresh restore, export, disposable
experiments and weekly triage together.

## Acceptance and tests

- Given a new operator, when they follow the dogfooding guide, then they can
  start a pinned single-node SQLite instance, create two accounts, back up the
  complete workspace with uploads, restore it into a fresh destination, export
  readable Markdown and keep destructive tests in a disposable copy.
- Given the conlang workspace, when the four-week cycle runs, then daily use,
  collaboration, resilience and triage each have explicit steps and a log
  template.
- Given the documentation gate, when it runs, then the new guide is linked
  from the documentation hub and contains the required recovery steps.

## Plan

Add `docs/operations/dogfooding.md` with the operational commands, restore drill,
workspace structure, four-week cycle and triage template; link it from the
README and documentation index; add a docs drift test.
